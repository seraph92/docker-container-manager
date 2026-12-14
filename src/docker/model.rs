use std::path::PathBuf;
pub type ContainerId = String;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ContainerState {
    Running,
    Restarting,
    Paused,
    Created,
    Removing,
    Exited,
    Dead,
    Unknown,
}
// 정렬 순서는 "상태 정렬"에서 그대로 쓴다 (Running이 먼저)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    None,
    Starting,
    Healthy,
    Unhealthy,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PortMapping {
    pub ip: Option<String>,
    pub private: u16,
    pub public: Option<u16>,
    pub proto: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ComposeMeta {
    pub project: String,
    pub service: String,
    pub working_dir: Option<PathBuf>,
    pub config_files: Vec<PathBuf>,
    pub container_number: Option<u32>,
    pub oneoff: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ContainerInfo {
    pub id: ContainerId,
    pub name: String,
    pub image: String,
    pub state: ContainerState,
    pub status_text: String,
    pub health: Health,
    pub created: i64,
    pub ports: Vec<PortMapping>,
    pub compose: Option<ComposeMeta>,
    pub tty: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProjectKey {
    Compose(String),
    Standalone,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectInfo {
    pub key: ProjectKey,
    pub working_dir: Option<PathBuf>,
    pub config_files: Vec<PathBuf>,
    pub containers: Vec<ContainerId>,
    pub files_ok: bool,
    pub missing: Vec<PathBuf>,
    pub ghost: bool,
}

#[derive(Default, Clone, Debug)]
pub struct EngineInfo {
    pub version: String,
    pub api_version: String,
    pub ncpu: u32,
    pub mem_total: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DockerEvent {
    ContainerChanged {
        id: ContainerId,
        action: String,
    },
    ContainerDied {
        id: ContainerId,
        name: String,
        exit_code: Option<i64>,
    },
    ContainerOom {
        id: ContainerId,
        name: String,
    },
    HealthChanged {
        id: ContainerId,
        name: String,
        health: Health,
    },
}
#[derive(Default)]
pub struct ContainerDetail {
    pub id: ContainerId,
    pub name: String,
    pub image: String,
    pub created: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub restart_policy: String,
    pub restart_count: i64,
    pub entrypoint: Vec<String>,
    pub cmd: Vec<String>,
    pub working_dir: String,
    pub user: String,
    pub env: Vec<(String, String)>,
    pub mounts: Vec<MountInfo>,
    pub networks: Vec<NetInfo>,
    pub ports: Vec<PortMapping>,
    pub labels: Vec<(String, String)>,
    pub tty: bool,
    pub exit_code: Option<i64>,
    pub oom_killed: bool,
}

#[derive(Default)]
pub struct ProcessTable {
    pub titles: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

pub struct MountInfo {
    pub kind: String,
    pub source: String,
    pub destination: String,
    pub mode: String,
    pub rw: bool,
}
pub struct NetInfo {
    pub name: String,
    pub ip: String,
    pub gateway: String,
    pub mac: String,
    pub aliases: Vec<String>,
}
