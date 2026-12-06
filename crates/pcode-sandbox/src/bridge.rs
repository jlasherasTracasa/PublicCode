//! Puente TCP a un socket Unix para la red filtrada de la sandbox.

/// Reenvía cada conexión que llega a `listener` al socket Unix `socket`, en ambos sentidos.
#[cfg(unix)]
pub async fn bridge(
    listener: tokio::net::TcpListener,
    socket: std::path::PathBuf,
) -> std::io::Result<()> {
    loop {
        let (mut tcp, peer) = listener.accept().await?;
        let socket = socket.clone();
        tokio::spawn(async move {
            let mut unix = match tokio::net::UnixStream::connect(&socket).await {
                Ok(unix) => unix,
                Err(error) => {
                    tracing::warn!(%peer, socket = %socket.display(), %error, "no se pudo abrir el socket del proxy");
                    return;
                }
            };
            if let Err(error) = tokio::io::copy_bidirectional(&mut tcp, &mut unix).await {
                tracing::warn!(%peer, %error, "falló una conexión del puente");
            }
        });
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::path::Path;
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpStream, UnixListener};
    use tokio::time::timeout;

    const WAIT: Duration = Duration::from_secs(5);

    async fn spawn_echo(path: &Path) -> tokio::task::JoinHandle<()> {
        let listener = UnixListener::bind(path).unwrap();
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                tokio::spawn(async move {
                    let mut data = vec![0; 1024];
                    loop {
                        let read = match stream.read(&mut data).await {
                            Ok(0) | Err(_) => break,
                            Ok(read) => read,
                        };
                        if stream.write_all(&data[..read]).await.is_err() {
                            break;
                        }
                    }
                });
            }
        })
    }

    async fn spawn_bridge(
        socket: std::path::PathBuf,
    ) -> (u16, tokio::task::JoinHandle<std::io::Result<()>>) {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        (port, tokio::spawn(bridge(listener, socket)))
    }

    async fn round_trip(port: u16, message: &[u8]) -> Vec<u8> {
        timeout(WAIT, async {
            let mut client = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            client.write_all(message).await.unwrap();
            let mut received = vec![0; message.len()];
            client.read_exact(&mut received).await.unwrap();
            received
        })
        .await
        .expect("el eco TCP agotó el tiempo")
    }

    #[tokio::test]
    async fn puente_reenvia() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("eco.sock");
        let echo = spawn_echo(&socket).await;
        let (port, puente) = spawn_bridge(socket).await;
        assert_eq!(round_trip(port, b"hola").await, b"hola");
        puente.abort();
        echo.abort();
    }

    #[tokio::test]
    async fn puente_dos_conexiones_a_la_vez() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("eco.sock");
        let echo = spawn_echo(&socket).await;
        let (port, puente) = spawn_bridge(socket).await;
        let (one, two) = timeout(WAIT, async {
            tokio::join!(round_trip(port, b"uno"), round_trip(port, b"dos"))
        })
        .await
        .expect("los ecos simultáneos agotaron el tiempo");
        assert_eq!(one, b"uno");
        assert_eq!(two, b"dos");
        puente.abort();
        echo.abort();
    }

    #[tokio::test]
    async fn puente_sin_socket_cierra_la_conexion() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("eco.sock");
        let (port, puente) = spawn_bridge(socket.clone()).await;

        timeout(WAIT, async {
            let mut client = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            let mut byte = [0; 1];
            assert_eq!(client.read(&mut byte).await.unwrap(), 0);
        })
        .await
        .expect("el puente no cerró la conexión sin socket");

        let echo = spawn_echo(&socket).await;
        assert_eq!(round_trip(port, b"sigue").await, b"sigue");
        puente.abort();
        echo.abort();
    }
}
