#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    clap::ValueEnum,
)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    En,
    Ko,
}

macro_rules! define_keys {
 ($($key:ident => ($en:literal, $ko:literal)),+ $(,)?) => {
 #[derive(Clone,Copy,Debug,PartialEq,Eq)]
 pub enum Key { $($key),+ }
 impl Key {
 pub fn name(self) -> &'static str {
 match self { $(Key::$key => stringify!($key)),+ }
 }
 pub fn from_name(name: &str) -> Option<Key> {
 match name { $(stringify!($key) => Some(Key::$key),)+ _ => None }
 }
 }
 pub const ALL:&[Key]=&[$(Key::$key),+];
 pub mod en {
 use super::Key;
 pub fn get(key:Key)->&'static str { match key { $(Key::$key=>$en),+ } }
 }
 pub mod ko {
 use super::Key;
 pub fn get(key:Key)->Option<&'static str> { match key { $(Key::$key=>Some($ko).filter(|s| !s.is_empty())),+ } }
 }
 }
}
define_keys! {
 LocalBuild => ("Local Compose build. Return to the project and press B to rebuild and deploy.","Compose 로컬 빌드입니다. 목록에서 해당 프로젝트를 선택하고 B로 다시 빌드·배포하세요."),

 SudoGroup => ("Cannot access {path}. Retry this session with Docker group privileges via sudo? [y/N]","{path}에 접근할 수 없습니다. sudo로 이번 세션에 Docker 그룹 권한을 적용할까요? [y/N]"),
 RegistryDenied => ("Registry access denied ({host}). Press l to log in or check repository access.","레지스트리 접근 거부 ({host}). l 키로 로그인하거나 저장소 접근 권한을 확인하세요."),
 LoginAsk => ("Run docker login for {host}? Docker may save credentials.","{host}에 docker login을 실행할까요? Docker가 인증 정보를 저장할 수 있습니다."),
 LoginOk => ("Logged in. Retry u to check or p to pull.","로그인했습니다. u로 다시 확인하거나 p로 받으세요."),
 LoginFail => ("Docker login failed or was cancelled.","Docker 로그인이 실패했거나 취소됐습니다."),
 NoTag => ("No repository tag. Select a tagged image.","저장소 태그가 없습니다. 태그가 있는 이미지를 선택하세요."),
 NoDigest => ("No comparable registry digest for this image.","이 이미지에 비교 가능한 레지스트리 다이제스트가 없습니다."),

 VolumeKeys => ("n create local volume","n 로컬 볼륨 생성"),
 NewVolume => ("Create local volume","로컬 볼륨 생성"),
 InvalidVolume => ("Use at least two characters, starting with a letter or digit [A-Za-z0-9_.-]","영문 또는 숫자로 시작하는 두 글자 이상을 입력하세요 [A-Za-z0-9_.-]"),
 ExistingVolume => ("A volume with this name already exists","같은 이름의 볼륨이 이미 있습니다"),

 ActMenu => ("Menu","메뉴"),
 HelpMenu => ("Open menu · Focus list or detail","메뉴 열기 · 목록과 상세 간 이동"),
 MenuEdit => ("Edit Compose and deploy","Compose 편집 및 배포"),
 MenuRange => ("Log range (Logs tab)","로그 기간 (로그 탭)"),
 MenuExec => ("Run container command","컨테이너 명령 실행"),
 MenuForget => ("Unregister down stack","내린 스택 등록 해제"),
 MenuDelete => ("Delete down stack YAML","내린 스택 YAML 삭제"),
 MenuHint => ("j/k move · Enter choose · q back","j/k 이동 · Enter 선택 · q 뒤로"),
 NeedLogs => ("Open the Logs tab first","먼저 로그 탭을 여세요"),

 ConfirmRecreate => ("Force recreate the following service in {name}?","{name} 프로젝트의 다음 서비스를 강제로 재생성할까요?"),

 Forget => ("Unregister","등록 해제"),
 ForgetStack => ("Unregister down stack · type project name","내린 스택 등록 해제 · 프로젝트 이름 입력"),
 DeleteFile => ("Delete Compose file · type down project name","Compose 파일 삭제 · 내린 프로젝트 이름 입력"),
 DownFirst => ("Select a down stack and enter its exact name","내린 스택을 선택하고 정확한 이름을 입력하세요"),
 HelpDown => ("Unregister / delete YAML after down","내린 후 등록 해제 / YAML 삭제"),
 HelpAdvanced => ("Log range · Custom exec · Search regex with re:","로그 기간 · 명령 실행 · re: 정규식 검색"),

 Build => ("Build and deploy","빌드 후 배포"),
 Recreate => ("Recreate service","서비스 재생성"),
 ConfirmRemove => ("Remove container {name}?","컨테이너 {name} 삭제?"),
 HelpMore => ("Build · Recreate service · Remove container","빌드 · 서비스 재생성 · 컨테이너 삭제"),
 Period => ("Log range · Unix seconds: since until (0 = open)","로그 범위 · 유닉스 초: 시작 종료 (0 = 제한 없음)"),
 Command => ("Exec · program and space-separated arguments","실행 · 프로그램과 공백으로 구분한 인수"),
 InvalidValue => ("Invalid input","잘못된 입력"),

 HelpStacks => ("Edit · New nginx / Redis · Images / Volumes / Networks","편집 · nginx / Redis 생성 · 이미지 / 볼륨 / 네트워크"),
 EditFailed => ("Editor or Compose validation failed. Deployment skipped.","편집 또는 Compose 검증 실패. 배포를 건너뜁니다."),
 NewWeb => ("New nginx stack · name","nginx 스택 생성 · 이름"),
 NewCache => ("New Redis stack · name","Redis 스택 생성 · 이름"),
 InvalidStack => ("Choose a unique name matching [a-z0-9][a-z0-9_-]*","중복되지 않는 이름을 입력하세요 [a-z0-9][a-z0-9_-]*"),
 NoRoot => ("Add a stack root in Settings (,) first","먼저 환경설정(,)에서 스택 루트를 추가하세요"),
 Images => ("Images","이미지"),
 Volumes => ("Volumes","볼륨"),
 Networks => ("Networks","네트워크"),
 HubSearch => ("Docker Hub search","Docker Hub 검색"),
 PullImage => ("Pull image:tag","이미지:태그 받기"),
 NewBridge => ("Create bridge","브리지 생성"),
 Attach => ("Connect container","컨테이너 연결"),
 Detach => ("Disconnect container","컨테이너 연결 해제"),
 UpdateFound => ("Remote digest differs · p pull","원격 다이제스트가 다름 · p 받기"),
 CurrentImage => ("Digest matches","다이제스트 일치"),
 ResourceDone => ("Docker resource operation completed","Docker 리소스 작업 완료"),
 DeleteResource => ("Delete","삭제"),
 PruneImages => ("Prune dangling images on host?","호스트의 댕글링 이미지 정리?"),
 PruneVolumes => ("Delete unused anonymous volumes and their data on host?","호스트의 미사용 익명 볼륨과 데이터 삭제?"),
 PruneNetworks => ("Prune unused networks on host?","호스트의 미사용 네트워크 정리?"),
 ResourceKeys => ("↑↓ select · r refresh · d delete · P prune · m menu · q back","↑↓ 선택 · r 새로고침 · d 삭제 · P 정리 · m 메뉴 · q 뒤로"),
 ImageKeys => ("p pull · u check update · / search Hub · Enter tags / pull","p 받기 · u 업데이트 확인 · / Hub 검색 · Enter 태그 / 받기"),
 NetworkKeys => ("n create bridge · + connect · - disconnect","n 브리지 생성 · + 연결 · - 해제"),
 UnusedResource => ("Unused","미사용"),
 AcceptTask => ("y confirm · Esc cancel","y 확인 · Esc 취소"),
 HelpNav => ("Move · First / last · Page · Half page","이동 · 처음 / 끝 · 페이지 · 반 페이지"),
 HelpExpand => ("Collapse / expand · Toggle · Open logs","접기 / 펼치기 · 전환 · 로그 열기"),
 HelpTabs => ("Focus · Zoom · Switch tab · Back","포커스 · 확대 · 탭 전환 · 뒤로"),
 HelpMouseActions => ("Click to select · Double-click to expand or open logs","클릭으로 선택 · 더블클릭으로 펼치기 또는 로그 열기"),
 HelpWheel => ("Wheel scrolls the panel under the pointer","휠로 포인터 아래 패널 스크롤"),
 HelpQuit => ("Quit · Force quit","종료 · 즉시 종료"),
 HelpPanels => ("Help · Settings · History · Operations · Mouse","도움말 · 환경설정 · 이력 · 작업 · 마우스"),
 HelpLogControl => ("Stop · Restart · Kill · Shell","중지 · 재시작 · 강제 종료 · 셸"),
 HelpControl => ("Start · Stop · Restart · Kill · Shell","시작 · 중지 · 재시작 · 강제 종료 · 셸"),
 HelpProject => ("Compose up · Down · Pull · YAML","올리기 · 내리기 · 받기 · YAML"),
 HelpFind => ("Filter · Sort · Info","필터 · 정렬 · 정보"),
 HelpScroll => ("Scroll · First / last · Page","스크롤 · 처음 / 끝 · 페이지"),
 HelpLabels => ("Reveal values · Expand labels","값 보기 · 라벨 펼치기"),
 HelpFollow => ("Follow · Toggle follow · Clear","따라가기 · 따라가기 전환 · 지우기"),
 HelpSearch => ("Search · Next / previous match","검색 · 다음 / 이전 일치"),
 HelpLogOptions => ("Time · Wrap · Horizontal scroll · Save","시각 · 줄바꿈 · 가로 스크롤 · 저장"),
 HelpSettings => ("Select · Change · Close","선택 · 변경 · 닫기"),
 HelpConfirm => ("Confirm · Cancel · Switch button","확정 · 취소 · 버튼 이동"),
 JobOutputDropped => ("… {n} output lines dropped while the screen was suspended","… 화면이 일시 중단된 동안 출력 {n}줄을 버렸습니다"),
 EditorNotFound => ("No editor found. Set VISUAL or EDITOR.","편집기를 찾을 수 없습니다. VISUAL 또는 EDITOR를 지정하세요."),
 EditInvalid => ("Compose file is invalid","Compose 파일이 올바르지 않습니다"),
 EditInvalidKeys => ("e edit again  Esc cancel","e 다시 편집  Esc 취소"),
 DeployTitle => ("Deploy {name}? Changes in {file}","{name} 배포할까요? {file} 변경 내용"),
 DeployKeys => ("y deploy  e edit again  Esc cancel","y 배포  e 다시 편집  Esc 취소"),
 EditNoChanges => ("No changes","변경 사항 없음"),
 DiffTooLarge => ("Too large to compare","너무 커서 비교할 수 없습니다"),
 TagsHubOnly => ("Tag listing supports Docker Hub only","태그 조회는 Docker Hub만 지원합니다"),
 TagsInvalid => ("Invalid Docker Hub repository name","Docker Hub 저장소 이름이 올바르지 않습니다"),
 TagsCurlMissing => ("curl is required to list Docker Hub tags","Docker Hub 태그를 조회하려면 curl이 필요합니다"),
 TagsScope => ("Docker Hub, first 100 tags","Docker Hub, 처음 100개 태그"),
 SettingsRoots => ("Stack roots ({n})","스택 루트 ({n})"),
 RootsTitle => ("Stack roots","스택 루트"),
 RootsKeys => ("a add  x remove  Esc close","a 추가  x 삭제  Esc 닫기"),
 RootAdd => ("Path to add","추가할 경로"),
 RootNotDir => ("Not a directory: {path}","디렉터리가 아닙니다: {path}"),
 RootDuplicate => ("Already added: {path}","이미 추가된 경로입니다: {path}"),
 RootRemoveAsk => ("Remove {path} from stack roots? Files are kept.","{path}를 스택 루트에서 뺄까요? 파일은 유지됩니다."),
 HistAll => ("All","전체"),
 HistAlerts => ("Alerts","알림"),
 HistJobs => ("Jobs","작업"),
 HistConnection => ("Connection","연결"),
 HistOther => ("Other","기타"),
 HistFilterKey => ("f filter: {name}","f 필터: {name}"),
 HistShellExit => ("{name}: shell exited ({code})","{name}: 셸 종료 ({code})"),
 HistShellFail => ("{name}: shell failed ({err})","{name}: 셸 실패 ({err})"),
 HistJobDone => ("✔ {op} {name} ({dur})","✔ {op} {name} ({dur})"),
 HistJobCancelled => ("– {op} {name} · cancelled","– {op} {name} · 취소됨"),
 HistJobFail => ("✖ {op} {name}: {err}","✖ {op} {name}: {err}"),
 HistResourceDone => ("✔ {name}","✔ {name}"),
 HistResourceFail => ("✖ {name}","✖ {name}"),
 HistError => ("✖ {err}","✖ {err}"),
 AlertRestartLoop => ("{name} restarted {n} times in {min} min","{name}: {min}분 동안 {n}회 재시작"),
 StatsNetRate => ("Net  {rin}/s in, {rout}/s out  (total {tin} / {tout})","네트워크  초당 수신 {rin}, 송신 {rout}  (누적 {tin} / {tout})"),
 StatsBlockRate => ("Disk  {rin}/s read, {rout}/s write  (total {tin} / {tout})","디스크  초당 읽기 {rin}, 쓰기 {rout}  (누적 {tin} / {tout})"),
 ListColImage => ("IMAGE","이미지"),
 SettingsLoopCount => ("Restart loop alert","재시작 반복 알림"),
 SettingsLoopWindow => ("Restart loop window","재시작 반복 판단 시간"),
 ValueOff => ("off","끔"),
 ValueTimes => ("{n} times","{n}회"),
 SettingsHook => ("Alert command","알림 명령"),
 ValueSet => ("set (edit config.toml)","설정됨 (config.toml에서 변경)"),
 ValueUnset => ("not set","없음"),
 HookFailed => ("Alert command failed: {err}","알림 명령 실패: {err}"),
 ActServiceUp => ("Up service","서비스 Up"),
 ActServicePull => ("Pull service","서비스 Pull"),
 ToastSelectComposeContainer => ("Select a container of a Compose service","Compose 서비스의 컨테이너를 선택하세요"),
 SettingsEditor => ("Compose editor","Compose 편집기"),
 SettingsEditorAuto => ("auto (VISUAL/EDITOR)","자동 (VISUAL/EDITOR)"),
 SettingsEditorCustom => ("custom ({cmd})","사용자 지정 ({cmd})"),
 EditorMissing => ("Editor not found: {cmd}","편집기를 찾을 수 없습니다: {cmd}"),
 MenuVersions => ("Switch / rollback version","버전 변경 / 되돌리기"),
 UpdateAvailableTitle => ("Update available","새 버전 있음"),
 UpdateSwitchTitle => ("Switch version","버전 변경"),
 UpdatePromptBody => ("Release {tag} is available (current: v{cur}). Download and restart?","새 버전 {tag}이 있습니다 (현재: v{cur}). 다운로드 후 재시작할까요?"),
 UpdateSwitchBody => ("Download release {tag} (current: v{cur}) and restart?","버전 {tag}을 다운로드해 (현재: v{cur}) 재시작할까요?"),
 UpdateNow => ("Update & restart","다운로드 및 재시작"),
 UpdateLater => ("Later","나중에"),
 UpdateDownloading => ("Downloading {tag}…","{tag} 다운로드 중…"),
 UpdateFailed => ("Update failed: {err}","업데이트 실패: {err}"),
 VersionsTitle => ("Releases (current: v{cur})","릴리스 목록 (현재: v{cur})"),
 VersionsLoading => ("Fetching releases…","릴리스 목록 불러오는 중…"),
 VersionsEmpty => ("No releases found","릴리스가 없습니다"),
 VersionsCurrent => ("current","현재"),
 VersionsHint => ("↑↓ select · Enter install & restart · r refresh · Esc close","↑↓ 선택 · Enter 설치 및 재시작 · r 새로고침 · Esc 닫기"),
 ComposeMissingTitle => ("docker compose not available","docker compose 없음"),
 ComposeMissingBody => ("The docker compose plugin is missing or invalid. Install the official plugin into ~/.docker/cli-plugins/docker-compose?","docker compose 플러그인이 없거나 유효하지 않습니다. ~/.docker/cli-plugins/docker-compose에 공식 플러그인을 설치할까요?"),
 ComposeInstallNow => ("Install plugin","플러그인 설치"),
 ComposeInstalling => ("Installing docker compose plugin…","docker compose 플러그인 설치 중…"),
 ComposeInstalled => ("Installed docker compose {ver}","docker compose {ver} 설치 완료"),
 ComposeInstallFailed => ("docker compose install failed: {err}","docker compose 설치 실패: {err}"),
 SettingsHint => ("j/k Select  ←/→ Change  Esc Close","j/k 선택  ←/→ 변경  Esc 닫기"),
 ActQuit => ("Quit","종료"),
 UiTooSmall => ("Terminal too small: {w}×{h} (need 80×24)","터미널이 너무 작습니다: {w}×{h} (80×24 이상 필요)"),
 ConfigAdjusted => ("Some config values were adjusted (see log)","일부 설정 값이 보정되었습니다 (로그 참고)"),
 ConfigParseError => ("Config file is invalid, using defaults: {err}","설정 파일 오류로 기본값을 사용합니다: {err}"),
 SumProjects => ("Projects {n}","프로젝트 {n}"),
 SumRunning => ("Running {r}/{t}","실행 {r}/{t}"),
 SumCpu => ("CPU {pct} ({cores} cores)","CPU {pct} ({cores}코어)"),
 SumMem => ("MEM {used} / {total}","메모리 {used} / {total}"),
 CommonOk => ("OK","확인"),
 CommonCancel => ("Cancel","취소"),
 CommonClose => ("Close","닫기"),
 CommonYes => ("Yes","예"),
 CommonNo => ("No","아니요"),
 CommonOn => ("On","켜짐"),
 CommonOff => ("Off","꺼짐"),
 CommonNone => ("(none)","(없음)"),
 ListTitle => ("Projects","프로젝트"),
 ListColName => ("NAME","이름"),
 ListColState => ("STATE","상태"),
 ListColCpu => ("CPU","CPU"),
 ListColMem => ("MEM","메모리"),
 ListColPorts => ("PORTS","포트"),
 ListStandalone => ("Standalone","단독 컨테이너"),
 ListDown => ("(down)","(내려감)"),
 ListOneoff => ("(run)","(일회성)"),
 ListEmpty => ("No containers","컨테이너가 없습니다"),
 ListNoMatch => ("No match for \"{q}\"","\"{q}\"와 일치하는 항목 없음"),
 ListSort => ("Sort: {key}","정렬: {key}"),
 SortName => ("name","이름"),
 SortStatus => ("status","상태"),
 SortCpu => ("CPU","CPU"),
 SortMem => ("memory","메모리"),
 DetailTitle => ("Detail","상세"),
 TabInfo => ("Info","정보"),
 TabLogs => ("Logs","로그"),
 TabStats => ("Stats","리소스"),
 TabProcs => ("Procs","프로세스"),
 TabYaml => ("YAML","YAML"),
 InfoName => ("Name","이름"),
 InfoImage => ("Image","이미지"),
 InfoStatus => ("Status","상태"),
 InfoCreated => ("Created","생성"),
 InfoStarted => ("Started","시작"),
 InfoRestart => ("Restart policy","재시작 정책"),
 InfoCommand => ("Command","명령"),
 InfoWorkdir => ("Working dir","작업 디렉터리"),
 InfoUser => ("User","사용자"),
 InfoProject => ("Project","프로젝트"),
 InfoService => ("Service","서비스"),
 InfoPorts => ("Ports","포트"),
 InfoMounts => ("Mounts","마운트"),
 InfoNetworks => ("Networks","네트워크"),
 InfoEnv => ("Environment","환경변수"),
 InfoEnvHint => ("(v: reveal)","(v: 값 보기)"),
 InfoLabels => ("Labels","라벨"),
 InfoLabelsHint => ("(L: expand)","(L: 펼치기)"),
 InfoLoading => ("Loading…","불러오는 중…"),
 InfoError => ("Failed to load details: {err}","상세 정보를 불러오지 못했습니다: {err}"),
 ProjWorkdir => ("Directory","디렉터리"),
 ProjFiles => ("Compose files","Compose 파일"),
 ProjMissing => ("missing","없음"),
 ProjServices => ("Services","서비스"),
 ProjComposeOk => ("Compose actions available","Compose 작업 가능"),
 ProjComposeUnavailable => ("Compose actions unavailable: {reason}","Compose 작업 불가: {reason}"),
 StatsCpu => ("CPU","CPU"),
 StatsMem => ("Memory","메모리"),
 StatsNet => ("Network rx / tx","네트워크 수신 / 송신"),
 StatsBlock => ("Block read / write","디스크 읽기 / 쓰기"),
 StatsPids => ("PIDs","프로세스 수"),
 StatsDisabled => ("Resource stats are disabled in settings","설정에서 리소스 통계가 꺼져 있습니다"),
 StatsNotRunning => ("Container is not running","컨테이너가 실행 중이 아닙니다"),
 ProcsNotRunning => ("Container is not running","컨테이너가 실행 중이 아닙니다"),
 YamlReadError => ("Cannot read {path}: {err}","{path} 파일을 읽을 수 없습니다: {err}"),
 YamlTruncated => ("(truncated at 1 MiB)","(1 MiB에서 잘림)"),
 LogsTitle => ("Logs: {name}","로그: {name}"),
 LogsFollow => ("FOLLOW","따라가기"),
 LogsPaused => ("PAUSED +{n}","일시정지 +{n}"),
 LogsLoading => ("Loading logs…","로그를 불러오는 중…"),
 LogsEnded => ("stream ended","스트림 종료"),
 LogsReconnected => ("restarted","재시작됨"),
 LogsCleared => ("Log view cleared","로그 화면을 지웠습니다"),
 SearchPrompt => ("Search","검색"),
 SearchMatches => ("match {i}/{n}","일치 {i}/{n}"),
 SearchNoMatch => ("No match","일치 항목 없음"),
 SearchWrapped => ("Search wrapped","처음부터 다시 검색"),
 FilterPrompt => ("Filter","필터"),
 FilterActive => ("Filter: {q} (Esc to clear)","필터: {q} (Esc로 해제)"),
 SaveTitle => ("Save logs","로그 저장"),
 SaveContainer => ("Container","컨테이너"),
 SaveSource => ("Source","범위"),
 SaveBuffer => ("Buffer ({n} lines)","화면 버퍼 ({n}줄)"),
 SaveFull => ("Full log","전체 로그"),
 SavePath => ("Path","경로"),
 SaveTimestamps => ("Timestamps","타임스탬프"),
 SaveSave => ("Save","저장"),
 SaveOverwrite => ("Overwrite","덮어쓰기"),
 SaveDone => ("Saved logs to {path}","로그를 {path}에 저장했습니다"),
 SaveFailed => ("Failed to save logs: {err}","로그 저장 실패: {err}"),
 OpStart => ("Start","시작"),
 OpStop => ("Stop","중지"),
 OpRestart => ("Restart","재시작"),
 OpKill => ("Kill","강제 종료"),
 OpUp => ("Up","올리기"),
 OpDown => ("Down","내리기"),
 OpPull => ("Pull","이미지 받기"),
 OpShell => ("Shell","셸"),
 ConfirmStopContainer => ("Stop container \"{name}\"?","컨테이너 \"{name}\"을(를) 중지할까요?"),
 ConfirmRestartContainer => ("Restart container \"{name}\"?","컨테이너 \"{name}\"을(를) 재시작할까요?"),
 ConfirmKillContainer => ("Force kill container \"{name}\"? Unsaved data may be lost.","컨테이너 \"{name}\"을(를) 강제 종료할까요? 저장되지 않은 데이터가 손실될 수 있습니다."),
 ConfirmProjectOp => ("{op} all containers in project \"{name}\"?","프로젝트 \"{name}\"의 모든 컨테이너를 {op}할까요?"),
 ConfirmProjectList => ("({n} containers: {list})","(컨테이너 {n}개: {list})"),
 ConfirmMore => ("and {n} more","외 {n}개"),
 ConfirmDown => ("Run \"docker compose down\" for \"{name}\"? Containers and networks will be removed (volumes are kept).","\"{name}\"에 \"docker compose down\"을 실행할까요? 컨테이너와 네트워크가 삭제됩니다(볼륨은 유지)."),
 ConfirmUp => ("Run \"docker compose up -d\" for \"{name}\"?","\"{name}\"에 \"docker compose up -d\"를 실행할까요?"),
 ConfirmPull => ("Pull latest images for \"{name}\"? Running containers are not restarted.","\"{name}\"의 최신 이미지를 받을까요? 실행 중인 컨테이너는 재시작되지 않습니다."),
 ConfirmQuitJobs => ("{n} operation(s) still running. Quit and cancel them?","실행 중인 작업이 {n}개 있습니다. 종료하고 작업을 취소할까요?"),
 ConfirmResetSettings => ("Reset all settings to defaults?","모든 설정을 기본값으로 되돌릴까요?"),
 JobTitle => ("Operations","작업"),
 JobRunning => ("running","실행 중"),
 JobOk => ("ok","완료"),
 JobFailed => ("failed","실패"),
 JobCancelled => ("cancelled","취소됨"),
 JobBusy => ("Another operation is running on {name}","{name}에서 다른 작업이 실행 중입니다"),
 JobDone => ("{op} {name} ({dur})","{name} {op} 완료 ({dur})"),
 JobFail => ("{op} {name} failed: {err} — J: show output","{name} {op} 실패: {err} — J: 출력 보기"),
 JobCancelHint => ("c Cancel job","c 작업 취소"),
 ToastSelectContainer => ("Select a container","컨테이너를 선택하세요"),
 ToastSelectProject => ("Select a compose project","Compose 프로젝트를 선택하세요"),
 ToastNotRunning => ("Container is not running","컨테이너가 실행 중이 아닙니다"),
 ToastComposeUnavailable => ("docker compose is not available","docker compose를 사용할 수 없습니다"),
 ToastDockerCliMissing => ("docker CLI not found in PATH","PATH에서 docker CLI를 찾을 수 없습니다"),
 ToastFilesMissing => ("Compose files not found: {path}","Compose 파일이 없습니다: {path}"),
 ToastGhostOnlyUp => ("Project is down · use Up or Build","내려간 프로젝트입니다 · 올리기 또는 빌드를 선택하세요"),
 ToastContainerGone => ("Container no longer exists","컨테이너가 더 이상 존재하지 않습니다"),
 ToastDisconnected => ("Not connected to Docker","Docker에 연결되어 있지 않습니다"),
 ToastMouseOn => ("Mouse enabled","마우스 켜짐"),
 ToastMouseOff => ("Mouse disabled — terminal text selection available","마우스 꺼짐 — 터미널 텍스트 선택 가능"),
 ConnConnecting => ("Connecting to Docker…","Docker에 연결 중…"),
 ConnRetrying => ("Disconnected from Docker — retrying in {s}s","Docker 연결 끊김 — {s}초 후 재시도"),
 ConnConnected => ("Connected to Docker {ver}","Docker {ver}에 연결됨"),
 HistoryTitle => ("History","작업 이력"),
 HistoryEmpty => ("No activity yet","아직 기록이 없습니다"),
 AlertDied => ("{name} died (exit {code})","{name} 비정상 종료 (exit {code})"),
 AlertOom => ("{name} was killed: out of memory","{name}이(가) 메모리 부족으로 종료됨"),
 AlertUnhealthy => ("{name} is unhealthy","{name} 상태 이상(unhealthy)"),
 AlertRecovered => ("{name} is healthy again","{name} 정상(healthy)으로 복구됨"),
 ShellBanner => ("[dcm] {name}: type \"exit\" to return to dcm","[dcm] {name}: \"exit\"를 입력하면 dcm으로 돌아갑니다"),
 ShellPressEnter => ("[dcm] Press Enter to return","[dcm] Enter를 누르면 돌아갑니다"),
 ShellExited => ("Shell exited ({code})","셸 종료 ({code})"),
 ShellFailed => ("Failed to start shell: {err}","셸 실행 실패: {err}"),
 SettingsTitle => ("Settings","환경설정"),
 SettingsLanguage => ("Language","언어"),
 SettingsMouse => ("Mouse support","마우스 지원"),
 SettingsRefresh => ("Refresh interval","새로고침 주기"),
 SettingsStats => ("Resource stats","리소스 통계"),
 SettingsLogTail => ("Log tail lines","초기 로그 줄 수"),
 SettingsLogBuffer => ("Log buffer lines","로그 버퍼 줄 수"),
 SettingsLogTs => ("Log timestamps","로그 타임스탬프"),
 SettingsLogWrap => ("Log wrap","로그 줄바꿈"),
 SettingsLogAnsi => ("Log colors","로그 색상"),
 SettingsAnsiRender => ("Render","표시"),
 SettingsAnsiStrip => ("Strip","제거"),
 SettingsShell => ("Shell","셸"),
 SettingsShellCustom => ("custom: {list}","사용자 지정: {list}"),
 SettingsPassTerm => ("Pass TERM to shell","셸에 TERM 전달"),
 SettingsMask => ("Mask secrets","비밀값 가리기"),
 SettingsOneoff => ("Show one-off containers","일회성 컨테이너 표시"),
 SettingsReset => ("Reset to defaults","기본값으로 초기화"),
 SettingsSaved => ("Saved to {path}","{path}에 저장됨"),
 SettingsSaveFailed => ("Failed to save settings: {err}","설정 저장 실패: {err}"),
 LangEn => ("English","English"),
 LangKo => ("한국어","한국어"),
 HelpTitle => ("Help","도움말"),
 HelpGlobal => ("Global","전역"),
 HelpList => ("Project list","프로젝트 목록"),
 HelpLogs => ("Log view","로그 보기"),
 HelpDetail => ("Detail panel","상세 패널"),
 HelpMouse => ("Mouse","마우스"),
 HelpMouseSelectTip => ("To select text: Shift+drag, or press M to disable mouse","텍스트 선택: Shift+드래그, 또는 M으로 마우스 끄기"),
 HelpConfigPath => ("Config file: {path}","설정 파일: {path}"),
 HelpLogPath => ("Log file: {path}","로그 파일: {path}"),
 ActStart => ("Start","시작"),
 ActStop => ("Stop","중지"),
 ActRestart => ("Restart","재시작"),
 ActKill => ("Kill","강제종료"),
 ActShell => ("Shell","셸"),
 ActLogs => ("Logs","로그"),
 ActFilter => ("Filter","필터"),
 ActSort => ("Sort","정렬"),
 ActSettings => ("Settings","설정"),
 ActHelp => ("Help","도움말"),
 ActUp => ("Up","올리기"),
 ActDown => ("Down","내리기"),
 ActPull => ("Pull","받기"),
 ActYaml => ("YAML","YAML"),
 ActFollow => ("Follow","따라가기"),
 ActSearch => ("Search","검색"),
 ActNext => ("Next","다음"),
 ActTime => ("Time","시간"),
 ActWrap => ("Wrap","줄바꿈"),
 ActSave => ("Save","저장"),
 ActClear => ("Clear","지우기"),
 ActZoom => ("Zoom","확대"),
 ActBack => ("Back","뒤로"),
 ActList => ("List","목록"),
 ActTab => ("Tab","탭"),
 ActReveal => ("Reveal","값 보기"),
 StartSocketMissing => ("Docker socket not found at {path}. Is the Docker daemon running?","Docker 소켓 {path}이(가) 없습니다. Docker 데몬이 실행 중인지 확인하세요."),
 StartPermission => ("Permission denied on {path}. Run: sudo usermod -aG docker $USER (then log in again)","{path} 접근 권한이 없습니다. sudo usermod -aG docker $USER 실행 후 다시 로그인하세요."),
 StartPermissionMacos => ("Permission denied on {path}. Check socket permissions and Docker runtime settings.","{path} 접근 권한이 없습니다. 소켓 권한과 Docker 런타임 설정을 확인하세요."),
 StartUnsupportedHost => ("Remote Docker hosts are not supported (DOCKER_HOST={host})","원격 Docker 호스트는 지원하지 않습니다 (DOCKER_HOST={host})"),
 StartOther => ("Failed to connect to Docker: {err} (try --log-level debug)","Docker 연결 실패: {err} (--log-level debug로 자세히 확인)"),
 SumEngine => ("Docker {ver}","Docker {ver}"),
 ConfigSaveFailed => ("Could not save settings: {err}","설정을 저장할 수 없습니다: {err}"),
 JobHint => ("j/k Select  PgUp/PgDn Output  c Cancel job  Esc Close","j/k 선택  PgUp/PgDn 출력  c 작업 취소  Esc 닫기"),
 JobEmpty => ("No operations yet","아직 작업이 없습니다"),
 DialogHint => ("Tab Switch  Enter Select  Esc Cancel","Tab 이동  Enter 선택  Esc 취소"),
 ScrollHint => ("j/k Scroll  Esc Close","j/k 스크롤  Esc 닫기"),
 LogsWrap => ("wrap","줄바꿈"),
 LogsTime => ("ts","시각"),
 SaveHint => ("Tab Next  Space Toggle  Enter Save  Esc Cancel","Tab 이동  Space 변경  Enter 저장  Esc 취소"),
 InfoId => ("ID","ID"),
 InfoFinished => ("Finished","종료 시각"),
 InfoExit => ("Exit code","종료 코드"),
 InfoHide => ("(v: hide)","(v: 가리기)"),
 InfoCollapse => ("(L: collapse)","(L: 접기)"),
 InfoOom => ("Out of memory","메모리 부족"),
 ShellMissing => ("dcm: no shell found","dcm: 사용 가능한 셸이 없습니다"),
 WorkerFailed => ("Worker {name} stopped after three retries","{name} 작업자가 세 번 재시도한 뒤 중지되었습니다"),
 DebugPanic => ("Terminal recovery test","터미널 복구 테스트"),
}
pub fn tr(lang: Lang, key: Key) -> &'static str {
    match lang {
        Lang::En => en::get(key),
        Lang::Ko => ko::get(key).unwrap_or_else(|| en::get(key)),
    }
}
pub fn trf(lang: Lang, key: Key, args: &[(&str, &str)]) -> String {
    let mut rest = tr(lang, key);
    let mut out = String::new();
    while let Some((prefix, tail)) = rest.split_once('{') {
        let Some((name, suffix)) = tail.split_once('}') else {
            break;
        };
        out.push_str(prefix);
        if let Some((_, value)) = args.iter().find(|(k, _)| *k == name) {
            out.push_str(value)
        } else {
            out.push('{');
            out.push_str(name);
            out.push('}')
        }
        rest = suffix;
    }
    out.push_str(rest);
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn i18n_ko_complete() {
        for &k in ALL {
            assert!(ko::get(k).is_some(), "{k:?}");
            assert!(!en::get(k).is_empty())
        }
    }
    #[test]
    fn i18n_placeholders_match() {
        fn names(s: &str) -> std::collections::BTreeSet<&str> {
            s.split('{')
                .skip(1)
                .map(|p| p.split_once('}').unwrap().0)
                .collect()
        }
        for &k in ALL {
            assert_eq!(names(en::get(k)), names(tr(Lang::Ko, k)), "{k:?}")
        }
    }
    #[test]
    fn format_once() {
        assert_eq!(
            trf(Lang::En, Key::UiTooSmall, &[("w", "{h}"), ("h", "24")]),
            "Terminal too small: {h}×24 (need 80×24)"
        )
    }
    #[test]
    fn key_name_round_trip() {
        for &k in ALL {
            assert_eq!(Key::from_name(k.name()), Some(k), "{k:?}");
        }
        assert_eq!(Key::from_name("NonExistentKey"), None);
    }
}
