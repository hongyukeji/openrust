use std::{
    net::{SocketAddr, TcpListener},
    thread::{self, JoinHandle},
};
use tokio::sync::oneshot;
use tokio_stream::wrappers::TcpListenerStream;
use tonic::{Status, service::interceptor::InterceptedService, transport::Server};
use tonic_health::{ServingStatus, server::health_reporter};

pub struct HealthFixture {
    pub address: SocketAddr,
    shutdown: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl HealthFixture {
    pub fn start() -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let (shutdown, stopped) = oneshot::channel();
        let thread = thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                let (reporter, service) = health_reporter();
                reporter
                    .set_service_status("ready", ServingStatus::Serving)
                    .await;
                reporter
                    .set_service_status("stopped", ServingStatus::NotServing)
                    .await;
                let secured = InterceptedService::new(service, |request: tonic::Request<()>| {
                    if request
                        .metadata()
                        .get("authorization")
                        .is_some_and(|value| value == "Bearer admin-grpc-fixture-token")
                    {
                        Ok(request)
                    } else {
                        Err(Status::unauthenticated(
                            "grpc-fixture-authentication-required",
                        ))
                    }
                });
                Server::builder()
                    .add_service(secured)
                    .serve_with_incoming_shutdown(TcpListenerStream::new(listener), async {
                        let _ = stopped.await;
                    })
                    .await
                    .unwrap();
            });
        });
        Self {
            address,
            shutdown: Some(shutdown),
            thread: Some(thread),
        }
    }
}

impl Drop for HealthFixture {
    fn drop(&mut self) {
        let _ = self.shutdown.take().unwrap().send(());
        self.thread.take().unwrap().join().unwrap();
    }
}
