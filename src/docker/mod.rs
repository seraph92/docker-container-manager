pub mod logs;
pub mod registry;
pub mod resources;
pub use logs::{LogChunk, LogRequest, LogStream};
pub mod client;
mod convert;
pub mod group;
pub mod inventory;
mod model;
pub mod stats;
use futures::stream::BoxStream;
pub use model::*;

#[derive(Debug, thiserror::Error)]
pub enum DockerError {
    #[error("{0}")]
    Gone(String),
    #[error("{0}")]
    Other(String),
}
impl From<bollard::errors::Error> for DockerError {
    fn from(e: bollard::errors::Error) -> Self {
        match e {
            bollard::errors::Error::DockerResponseServerError {
                status_code: 404,
                message,
            } => Self::Gone(message),
            other => Self::Other(other.to_string()),
        }
    }
}
pub type Response<T> = Result<T, DockerError>;
pub trait DockerApi: Clone + Send + Sync + 'static {
    fn control(&self, id: &str, op: crate::jobs::Op) -> impl Future<Output = Response<()>> + Send;
    fn inspect(&self, id: &str) -> impl Future<Output = Response<ContainerDetail>> + Send;
    fn top(&self, id: &str) -> impl Future<Output = Response<ProcessTable>> + Send;
    fn engine_info(&self) -> impl Future<Output = Response<EngineInfo>> + Send;
    fn ping(&self) -> impl Future<Output = Response<()>> + Send;
    fn list_containers(&self) -> impl Future<Output = Response<Vec<ContainerInfo>>> + Send;
    fn stats(&self, id: &str) -> BoxStream<'static, Response<stats::RawStats>>;
    fn logs(&self, id: &str, req: LogRequest) -> BoxStream<'static, Response<LogChunk>>;
    fn events(&self) -> BoxStream<'static, Response<DockerEvent>>;
}
pub mod detail;
