use std::{cell::RefCell, collections::HashSet};

use slint::{ComponentHandle, Model, ModelTracker, VecModel};

use crate::{ManagerWindow, Notice, NoticeViewModel, Notices, NoticesViewModel, tr};

pub struct ErrorText {
    pub title: String,
    pub detail: String,
    pub code: String,
}

pub fn describe_error(raw: &str) -> ErrorText {
    let (code, rest) = split_code(raw);
    if code.is_empty() {
        let mut lines = raw.split('\n');
        let title = lines.next().unwrap_or("").to_string();
        let detail = lines.collect::<Vec<_>>().join("\n");
        return ErrorText {
            title,
            detail,
            code: String::new(),
        };
    }
    if code == "SHINKI_EMU_CORE_PACKAGE_TARGET" {
        return ErrorText {
            title: tr!("核心包与当前平台不匹配").into(),
            detail: core_target_detail(&rest),
            code,
        };
    }
    if let Some((title, detail)) = exact_text(&code) {
        return ErrorText {
            title: title.to_string(),
            detail: detail.to_string(),
            code,
        };
    }
    ErrorText {
        title: fallback_title(&code).to_string(),
        detail: rest,
        code,
    }
}

fn core_target_detail(target: &str) -> String {
    fn arch(arch: &str) -> Option<&'static str> {
        Some(match arch {
            "aarch64" => "ARM64",
            "x86_64" => "x86_64",
            "arm" | "armv7" => "ARM32",
            "x86" => "x86",
            _ => return None,
        })
    }

    let (format, architectures) = target.split_once(' ').unwrap_or((target, ""));
    let package_os = match format {
        "windows" => "Windows",
        "elf" => "Linux / Android / OpenHarmony（ELF）",
        "macho" => "macOS / iOS（Mach-O）",
        _ => return tr!("请选择与当前 Manager 的系统和 CPU 架构匹配的核心包。").into(),
    };
    let platform = if cfg!(target_env = "ohos") {
        "ohos"
    } else {
        std::env::consts::OS
    };
    let host_os = match platform {
        "android" => "Android",
        "ios" => "iOS",
        "linux" => "Linux",
        "macos" => "macOS",
        "ohos" => "OpenHarmony",
        "windows" => "Windows",
        other => other,
    };
    let host = format!(
        "{host_os} {}",
        arch(std::env::consts::ARCH).unwrap_or(std::env::consts::ARCH)
    );
    let architectures = architectures
        .split(',')
        .filter_map(arch)
        .collect::<Vec<_>>()
        .join(" / ");
    let package = if architectures.is_empty() {
        package_os.to_owned()
    } else {
        format!("{package_os} {architectures}")
    };
    tr!(
        "当前 Manager 为 {host}，所选包为 {package}。请选择适用于 {host} 的核心包。",
        host = host,
        package = package
    )
}

fn split_code(raw: &str) -> (String, String) {
    let token = raw
        .split(|c: char| c.is_whitespace() || c == ':')
        .next()
        .unwrap_or("");
    if !is_error_code(token) {
        return (String::new(), String::new());
    }
    let rest = raw
        .get(token.len()..)
        .unwrap_or("")
        .strip_prefix(": ")
        .unwrap_or("")
        .to_string();
    (token.to_string(), rest)
}

fn is_error_code(token: &str) -> bool {
    let Some(rest) = token.strip_prefix("SHINKI_EMU_") else {
        return false;
    };
    !rest.is_empty()
        && rest
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

fn exact_text(code: &str) -> Option<(&'static str, &'static str)> {
    Some(match code {
        "SHINKI_EMU_CORES_NOT_READY" => {
            (tr!("没有可用的模拟器"), tr!("请在“核心”页安装兼容核心。"))
        }
        "SHINKI_EMU_FAMILY_INITIALIZING" => (tr!("正在加载核心"), tr!("请稍候再试。")),
        "SHINKI_EMU_PREPARE_BUSY" => (tr!("正在扫描游戏目录"), tr!("扫描结束后再试。")),
        "SHINKI_EMU_PREPARE_NOT_CANCELLABLE" => (tr!("当前没有可取消的扫描"), ""),
        "SHINKI_EMU_PREPARE_RESTART_REQUIRED" => {
            (tr!("无法打开游戏库"), tr!("请重启 ShinkiEMU 后再试。"))
        }
        "SHINKI_EMU_SCAN_CANCELLED" => (tr!("已取消扫描"), tr!("资料库保持不变。")),
        "SHINKI_EMU_GAME_DIRECTORY_INVALID" => {
            (tr!("找不到文件夹"), tr!("请选择包含游戏的文件夹。"))
        }
        "SHINKI_EMU_GAME_DIRECTORY_IO"
        | "SHINKI_EMU_GAME_DIRECTORY_ENUMERATION"
        | "SHINKI_EMU_ANDROID_PICK_PERMISSION" => (
            tr!("无法读取文件夹"),
            tr!("请检查文件夹权限，或选择其他文件夹。"),
        ),
        "SHINKI_EMU_GAME_DIRECTORY_BOUNDS" => (tr!("扫描未完成"), ""),
        "SHINKI_EMU_GAME_PATH_UTF8" => (
            tr!("文件夹名称包含不支持的字符"),
            tr!("请重命名文件夹后再添加。"),
        ),
        "SHINKI_EMU_ANDROID_PICK_UNAVAILABLE" => (
            tr!("系统文件选择器不可用"),
            tr!("请在系统设置中启用“文件”应用后再试。"),
        ),
        "SHINKI_EMU_ANDROID_PICK_REQUEST" => {
            (tr!("无法打开文件选择器"), tr!("请重新打开文件选择器。"))
        }
        "SHINKI_EMU_ANDROID_PICK_RESULT" => (tr!("未能打开所选文件夹"), tr!("请重新选择文件夹。")),
        "SHINKI_EMU_ANDROID_PICK_COPY" => (
            tr!("无法复制所选内容"),
            tr!("请检查源文件是否可读、设备空间是否充足。"),
        ),
        "SHINKI_EMU_ANDROID_PICK_TYPE" => (tr!("不支持所选文件类型"), tr!("请选择受支持的文件。")),
        "SHINKI_EMU_ANDROID_STORAGE_SETTINGS" => (
            tr!("无法打开系统权限设置"),
            tr!("可在系统设置中为 ShinkiEMU 开启所有文件访问权限。"),
        ),
        "SHINKI_EMU_ANDROID_SHARE_DIAGNOSTICS" => {
            (tr!("无法分享诊断日志"), tr!("重新打开应用后再试。"))
        }
        "SHINKI_EMU_UNDO_UNAVAILABLE" => (
            tr!("没有可撤销的移除"),
            tr!("作品可以在 设置→库目录 中恢复。"),
        ),
        "SHINKI_EMU_OPEN_PATH_FAILED" => (tr!("无法打开所在目录"), tr!("系统文件管理器未能启动。")),
        "SHINKI_EMU_OPTICAL_NO_MEDIA" => (
            tr!("没有找到光盘"),
            tr!("请放入游戏数据光盘，等系统识别后再试。"),
        ),
        "SHINKI_EMU_OPTICAL_MEDIA_UNAVAILABLE" => (
            tr!("光盘已更换或取出"),
            tr!("请放回原光盘，或再次点“打开光驱”选择当前光盘。"),
        ),
        "SHINKI_EMU_KEY_CAPTURE_INACTIVE" => {
            (tr!("没有正在设置的按键"), tr!("请先点选要绑定的手柄按钮。"))
        }
        "SHINKI_EMU_PATCH_RECIPE_UNKNOWN" => (
            tr!("这个补丁不适用于所选游戏"),
            tr!("补丁列表可能已随元数据同步或模拟器选择更新，请重新选择。"),
        ),
        "SHINKI_EMU_PATCH_GAME_REQUIRED" => (
            tr!("请先选择游戏"),
            tr!("在补丁页的第一步选择要转换的游戏。"),
        ),
        "SHINKI_EMU_GAMEPAD_BUTTON_INVALID" => {
            (tr!("无法识别的手柄按钮"), tr!("请从按键列表中选择。"))
        }
        "SHINKI_EMU_FAMILY_SESSION_ALREADY_ACTIVE" => {
            (tr!("已有游戏正在运行"), tr!("请先返回游戏库结束当前游戏。"))
        }
        "SHINKI_EMU_SESSION_CLOSING" => (
            tr!("游戏正在关闭，请稍候"),
            tr!("核心释放完成后即可继续操作。"),
        ),
        "SHINKI_EMU_FAMILY_PROBE_REQUIRED" => {
            (tr!("这部作品尚未识别"), tr!("请重新扫描游戏目录。"))
        }
        "SHINKI_EMU_FAMILY_PROVIDER_SELECTION_REQUIRED" => (
            tr!("需要选择模拟器"),
            tr!("有多个模拟器可以运行这部作品，请在作品详情中选择一个。"),
        ),
        "SHINKI_EMU_GAME_NOT_FOUND" => {
            (tr!("找不到这部作品"), tr!("它可能已被移除，请刷新资料库。"))
        }
        "SHINKI_EMU_OWNER_ALREADY_STARTED" => {
            (tr!("核心已加载"), tr!("更换核心后需要重启 ShinkiEMU。"))
        }
        "SHINKI_EMU_OWNER_PANICKED" => (
            tr!("核心后台意外退出"),
            tr!("请重启 ShinkiEMU 并查看日志。"),
        ),
        "SHINKI_EMU_FAMILY_LOAD_LIBRARY" => (
            tr!("无法加载核心文件"),
            tr!("文件可能已损坏，或缺少它依赖的运行库。"),
        ),
        "SHINKI_EMU_FAMILY_LOAD_DESCRIPTOR" => (tr!("核心信息无效"), tr!("核心文件可能已损坏。")),
        "SHINKI_EMU_FAMILY_LOAD_DUPLICATE_PLUGIN" => (
            tr!("发现重复的核心"),
            tr!("同一个核心存在多份文件，已全部停用。删除多余的一份后重启。"),
        ),
        "SHINKI_EMU_FAMILY_LOAD_PATH" => {
            (tr!("核心文件位置无效"), tr!("请检查核心文件是否仍然存在。"))
        }
        "SHINKI_EMU_FAMILY_LOAD_POLICY" => (tr!("核心不符合安全要求"), tr!("已停用这个核心。")),
        "SHINKI_EMU_FAMILY_DIAGNOSTIC_INIT" => (tr!("核心诊断初始化失败"), tr!("请查看日志。")),
        "SHINKI_EMU_FAMILY_SCAN_DIRECTORY" => (tr!("无法读取核心目录"), tr!("请检查目录权限。")),
        "SHINKI_EMU_CORE_RETRY_UNAVAILABLE" => {
            (tr!("无法重试"), tr!("这个错误不支持重试，请结束游戏。"))
        }
        "SHINKI_EMU_INPUT_QUEUE_FULL" => (
            tr!("输入过多"),
            tr!("游戏未能及时处理输入，多余的输入已丢弃。"),
        ),
        "SHINKI_EMU_RENDER_PREFERENCE_INVALID" => (
            tr!("渲染分辨率设置无效"),
            tr!("预设只能选 720p、1080p、1440p 或 2160p，自定义宽高须在 1 到 16384 之间。"),
        ),
        "SHINKI_EMU_RENDER_EXTENT_UNSUPPORTED" => (
            tr!("自定义分辨率超出该模拟器支持范围"),
            tr!("请在游戏设置中查看该模拟器支持的分辨率范围。"),
        ),
        "SHINKI_EMU_EMULATOR_SELECTION_REQUIRED" => (
            tr!("需要先选择模拟器"),
            tr!("选定模拟器后才能修改这部作品的模拟器设置。"),
        ),
        "SHINKI_EMU_CONFIG_PATH_INVALID" => {
            (tr!("无法使用所选路径"), tr!("文件或目录不存在或无法访问。"))
        }
        "SHINKI_EMU_CONFIG_PATH_UTF8" => (
            tr!("所选路径包含无法保存的字符"),
            tr!("请把文件放到路径只含常规字符的位置后重新选择。"),
        ),
        "SHINKI_EMU_FAMILY_CONFIG" => (
            tr!("设置值无效"),
            tr!("取值不在允许范围内，已保留原来的设置。"),
        ),
        "SHINKI_EMU_RELEASE_ID_INVALID" => (
            tr!("发行版本编号无效"),
            tr!("VNDB 发行版本编号应为 r 加数字，例如 r12345，且不超过 64 个字符。"),
        ),
        "SHINKI_EMU_COMPATIBILITY_DUPLICATE" => (
            tr!("兼容性数据有重复条目"),
            tr!("同一发行版本和模拟器出现了多条记录，本次更新未采用。"),
        ),
        "SHINKI_EMU_TRANSLATION_PROFILE_REQUIRED" => (
            tr!("尚未配置翻译服务"),
            tr!("请在 设置→实时翻译 中填写并保存。"),
        ),
        "SHINKI_EMU_NETWORK_PERMISSION_REQUIRED" => (
            tr!("尚未允许联网"),
            tr!("需要先在 设置→联网与资料 中允许联网"),
        ),
        "SHINKI_EMU_BANGUMI_TOKEN_REQUIRED" => {
            (tr!("请填写 Bangumi 访问令牌"), tr!("令牌为空时无法保存。"))
        }
        "SHINKI_EMU_CORE_INSTALL_NAME" => (
            tr!("不是有效的核心文件"),
            tr!("请选择核心包（.zip）或文件名以 shinki_emu_ 开头的本系统动态库。"),
        ),
        "SHINKI_EMU_CORE_INSTALL_COPY" => {
            (tr!("复制核心文件失败"), tr!("请检查磁盘空间和目录权限。"))
        }
        "SHINKI_EMU_CORE_UNINSTALL_BUNDLED" => {
            (tr!("随包核心不能卸载"), tr!("可以安装同名核心来覆盖它。"))
        }
        "SHINKI_EMU_CORE_PENDING_APPLY" => (tr!("应用待安装的核心失败"), tr!("请查看日志后重试。")),
        "SHINKI_EMU_CORE_LAYOUT" => (
            tr!("核心目录结构不正确"),
            tr!("cores 下每个核心目录必须恰好包含一个 shinki_emu_ 核心库，请重新安装该核心。"),
        ),
        "SHINKI_EMU_CORE_PACKAGE_READ" => {
            (tr!("无法读取核心包"), tr!("请检查文件是否存在且可以访问。"))
        }
        "SHINKI_EMU_CORE_PACKAGE_FORMAT" => (
            tr!("无法打开核心包"),
            tr!("请选择完整的 ShinkiEMU 核心 ZIP 文件。"),
        ),
        "SHINKI_EMU_CORE_PACKAGE_BOUNDS" => (
            tr!("核心包过大"),
            tr!("核心包的文件数或解压后大小超出上限。"),
        ),
        "SHINKI_EMU_CORE_PACKAGE_PATH" => (
            tr!("核心包包含不安全的路径"),
            tr!("包内有绝对路径、上级目录或符号链接，已拒绝安装。"),
        ),
        "SHINKI_EMU_CORE_PACKAGE_DUPLICATE" => {
            (tr!("核心包包含重复文件"), tr!("已拒绝安装这个核心包。"))
        }
        "SHINKI_EMU_CORE_PACKAGE_MANIFEST" => (
            tr!("核心包的文件清单无效"),
            tr!("核心包缺少有效的 core.json，或清单与包内文件不一致。请重新下载完整的核心包。"),
        ),
        "SHINKI_EMU_CORE_PACKAGE_ABI" | "SHINKI_EMU_FAMILY_LOAD_ABI" => (
            tr!("核心与当前 Manager 的接口版本不兼容"),
            tr!("请安装与当前 Manager 版本匹配的核心，或同时更新 Manager 和核心。"),
        ),
        "SHINKI_EMU_CORE_UNSUPPORTED_TARGET" => (
            tr!("此核心在当前平台不可用"),
            tr!("请在核心页选择当前平台支持的核心。"),
        ),
        "SHINKI_EMU_CORE_UNKNOWN_PLUGIN" => (
            tr!("当前 Manager 无法识别此核心"),
            tr!("请确认下载的是 ShinkiEMU 核心。如果核心刚刚发布，请更新 Manager 后重试。"),
        ),
        "SHINKI_EMU_CORE_PACKAGE_RELEASE_UNSUPPORTED" => (
            tr!("此核心版本无法安装"),
            tr!("请选择适用于当前 Manager 和平台的正式核心版本。"),
        ),
        "SHINKI_EMU_CORE_PACKAGE_BINARY" => (
            tr!("无法加载核心库"),
            tr!("请安装与当前系统和 CPU 架构匹配的完整核心包。"),
        ),
        "SHINKI_EMU_CORE_PACKAGE_PLUGIN_MISMATCH" => (
            tr!("核心包与所选核心不符"),
            tr!("下载的核心包声明了另一个模拟器，已拒绝安装。"),
        ),
        "SHINKI_EMU_CORE_PACKAGE_HASH_MISMATCH" => (
            tr!("核心包文件校验失败"),
            tr!("包内文件的 SHA-256 与 core.json 不一致，已拒绝安装。"),
        ),
        "SHINKI_EMU_CORE_NOT_AVAILABLE" => (
            tr!("没有可安装的核心版本"),
            tr!("元数据中没有适用于当前平台和接口版本的发布，请先同步元数据。"),
        ),
        "SHINKI_EMU_CORE_DOWNLOAD_PENDING" => (tr!("核心正在下载"), tr!("请等待当前下载完成。")),
        "SHINKI_EMU_CORE_DOWNLOAD_DISABLED" => (
            tr!("此版本不提供在线核心下载"),
            tr!("已安装和随附的核心照常可用。"),
        ),
        "SHINKI_EMU_CORE_DOWNLOAD_URL" => (
            tr!("核心下载地址无效"),
            tr!("只允许从 GitHub Releases 下载核心。"),
        ),
        "SHINKI_EMU_CORE_DOWNLOAD_REDIRECT" => (
            tr!("核心下载被重定向到未知地址"),
            tr!("只允许跳转到 GitHub 的发布文件服务器，已停止下载。"),
        ),
        "SHINKI_EMU_CORE_DOWNLOAD_NETWORK" => (tr!("核心下载失败"), tr!("请检查网络连接后重试。")),
        "SHINKI_EMU_CORE_DOWNLOAD_SIZE" => (
            tr!("核心包大小不符"),
            tr!("下载的文件大小与元数据记录不一致，已丢弃。"),
        ),
        "SHINKI_EMU_CORE_DOWNLOAD_HASH_MISMATCH" => (
            tr!("核心包校验失败"),
            tr!("下载文件的 SHA-256 与元数据记录不一致，已丢弃。"),
        ),
        "SHINKI_EMU_SNACKBAR_ACTION_UNAVAILABLE" => {
            (tr!("这个操作已失效"), tr!("提示已过期，请重新操作。"))
        }
        "SHINKI_EMU_METADATA_HASH_MISMATCH" => (
            tr!("元数据校验失败"),
            tr!("下载的文件与索引记录不一致，已保留原有数据。"),
        ),
        "SHINKI_EMU_METADATA_CACHE_WRITE" => (
            tr!("无法保存元数据"),
            tr!("写入数据目录失败，已保留原有数据。请检查磁盘空间和目录权限。"),
        ),
        "SHINKI_EMU_METADATA_CACHE_READ" => {
            (tr!("无法读取元数据缓存"), tr!("请检查数据目录权限。"))
        }
        "SHINKI_EMU_METADATA_CACHE_INVALID" => (
            tr!("元数据内容无效"),
            tr!("同步到的数据无法解析，已保留原有数据。"),
        ),
        "SHINKI_EMU_METADATA_REQUEST_REJECTED" => (
            tr!("作品资料服务拒绝了请求"),
            tr!("请更新 ShinkiEMU 后重试。"),
        ),
        "SHINKI_EMU_METADATA_RATE_LIMITED" => (tr!("作品资料请求过于频繁"), tr!("请稍候再试。")),
        "SHINKI_EMU_METADATA_VNDB_MAPPING_REQUIRED" => (
            tr!("未找到对应的 VNDB 作品"),
            tr!("请在作品资料中输入 VNDB vID，或按作品名搜索并选择对应作品。"),
        ),
        "SHINKI_EMU_METADATA_ASSOCIATION_CONFLICT" => (
            tr!("作品资料关联有冲突"),
            tr!("请核对已有绑定。确认要替换后，先解除关联，再输入正确的 VNDB vID。"),
        ),
        "SHINKI_EMU_VNDB_IDENTITY_REQUIRED" => (
            tr!("请先关联 VNDB 作品"),
            tr!("在游戏设置的作品资料页输入 VNDB vID 或搜索作品。"),
        ),
        "SHINKI_EMU_BANGUMI_IDENTITY_REQUIRED" => (
            tr!("缺少对应的 Bangumi 条目"),
            tr!("请刷新已关联的作品资料，再试一次。"),
        ),
        "SHINKI_EMU_PRESET_INVALID" => (
            tr!("推荐配置无法套用"),
            tr!("其中有当前模拟器不支持的设置项或取值，已恢复原来的设置。"),
        ),
        "SHINKI_EMU_PRESET_UNAVAILABLE" => (
            tr!("没有推荐配置"),
            tr!("当前发行版本和模拟器没有推荐配置。"),
        ),
        "SHINKI_EMU_LOG_READ" => (tr!("无法读取日志"), tr!("请检查数据目录权限。")),
        "SHINKI_EMU_ENGINE_ACTION_UNAVAILABLE" => {
            (tr!("当前无法执行这个操作"), tr!("请在游戏画面中稍后再试。"))
        }
        _ => return None,
    })
}

fn fallback_title(code: &str) -> &'static str {
    let rest = code.strip_prefix("SHINKI_EMU_").unwrap_or(code);
    match rest.split('_').next().unwrap_or("") {
        "FAMILY" | "CORE" | "CORES" | "MODULE" | "OWNER" | "PROBE" | "EMULATOR" | "STATIC"
        | "MUSICA" | "FVP" | "SESSION" => tr!("模拟器核心出错"),
        "HOST" | "WINDOW" | "GPU" | "FRAME" | "SLINT" | "SYSTEM" | "OUT" | "RENDER" => {
            tr!("窗口或显示出错")
        }
        "TEXT" | "TRANSLATION" | "EXTENSION" => tr!("实时翻译出错"),
        "METADATA" | "VNDB" | "BANGUMI" | "NETWORK" | "RELEASE" => tr!("作品资料服务出错"),
        "COMPATIBILITY" => tr!("兼容性数据出错"),
        "FILTER" | "EFFECT" | "DXC" => tr!("画面滤镜出错"),
        "PATCH" => tr!("文件补丁处理失败"),
        "INPUT" | "GAMEPAD" => tr!("输入设备出错"),
        "LIBRARY" | "GAME" | "CASE" | "SEARCH" | "DATA" | "EXECUTABLE" | "PREPARE" | "SCAN"
        | "OPEN" => tr!("游戏库出错"),
        "OPTICAL" => tr!("无法读取光驱"),
        "PRESET" => tr!("推荐配置出错"),
        "AUDIO" => tr!("声音输出出错"),
        "MODAL" | "MANAGER" => tr!("管理器出错"),
        "WEB" => tr!("网页登录出错"),
        _ => tr!("发生错误"),
    }
}

pub(crate) struct NoticeModel {
    rows: VecModel<Notice>,
    priority: RefCell<Option<NoticeViewModel>>,
    model_items: RefCell<Vec<NoticeViewModel>>,
    host_items: RefCell<Vec<NoticeViewModel>>,
    dismissed: RefCell<HashSet<String>>,
}

impl NoticeModel {
    pub(crate) fn new() -> Self {
        Self {
            rows: VecModel::default(),
            priority: RefCell::new(None),
            model_items: RefCell::new(Vec::new()),
            host_items: RefCell::new(Vec::new()),
            dismissed: RefCell::new(HashSet::new()),
        }
    }

    pub(crate) fn set_model(&self, notices: &NoticesViewModel) {
        if *self.priority.borrow() == notices.priority
            && *self.model_items.borrow() == notices.items
        {
            return;
        }
        let mut dismissed = self.dismissed.borrow_mut();
        let host = self.host_items.borrow();
        dismissed.retain(|id| {
            notices.priority.as_ref().is_some_and(|item| item.id == *id)
                || notices.items.iter().any(|item| item.id == *id)
                || host.iter().any(|item| item.id == *id)
        });
        drop(host);
        self.priority.borrow_mut().clone_from(&notices.priority);
        self.model_items.borrow_mut().clone_from(&notices.items);
        drop(dismissed);
        self.rebuild();
    }

    pub(crate) fn report(&self, raw: &str) {
        let text = describe_error(raw);
        let id = format!(
            "host:{}",
            if text.code.is_empty() {
                text.title.as_str()
            } else {
                text.code.as_str()
            }
        );
        let mut host = self.host_items.borrow_mut();
        host.retain(|item| item.id != id);
        host.insert(
            0,
            NoticeViewModel {
                id: id.clone(),
                severity: "error".into(),
                title: text.title,
                detail: text.detail,
                code: text.code,
                core: String::new(),
            },
        );
        host.truncate(5);
        drop(host);
        self.dismissed.borrow_mut().remove(&id);
        self.rebuild();
    }

    pub(crate) fn dismiss(&self, id: &str) {
        self.dismissed.borrow_mut().insert(id.to_string());
        self.host_items.borrow_mut().retain(|item| item.id != id);
        self.rebuild();
    }

    fn rebuild(&self) {
        let dismissed = self.dismissed.borrow();
        let mut rows = Vec::new();
        if let Some(item) = self
            .priority
            .borrow()
            .as_ref()
            .filter(|item| !dismissed.contains(&item.id))
        {
            rows.push(to_notice(item));
        }
        for item in self.host_items.borrow().iter() {
            if !dismissed.contains(&item.id) {
                rows.push(to_notice(item));
            }
        }
        for item in self.model_items.borrow().iter() {
            if !dismissed.contains(&item.id) {
                rows.push(to_notice(item));
            }
        }
        self.rows.set_vec(rows);
    }
}

fn to_notice(item: &NoticeViewModel) -> Notice {
    Notice {
        id: item.id.as_str().into(),
        severity: item.severity.as_str().into(),
        title: item.title.as_str().into(),
        detail: item.detail.as_str().into(),
        code: item.code.as_str().into(),
        core: item.core.as_str().into(),
    }
}

impl Model for NoticeModel {
    type Data = Notice;
    fn row_count(&self) -> usize {
        self.rows.row_count()
    }
    fn row_data(&self, row: usize) -> Option<Notice> {
        self.rows.row_data(row)
    }
    fn model_tracker(&self) -> &dyn ModelTracker {
        self.rows.model_tracker()
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

pub fn report_error(window: &ManagerWindow, raw: &str) {
    let items = window.global::<Notices>().get_items();
    if let Some(model) = items.as_any().downcast_ref::<NoticeModel>() {
        model.report(raw);
        return;
    }
    tracing::error!(event = "shinki.emu.manager.notice_model_missing", raw);
}

#[cfg(test)]
mod tests {
    use super::describe_error;

    #[test]
    fn describe_error_falls_back_by_family_token() {
        let text = describe_error("SHINKI_EMU_FILTER_FOO: bad");
        assert_eq!(text.detail, "bad");
        assert_eq!(text.code, "SHINKI_EMU_FILTER_FOO");
    }

    #[test]
    fn wrong_core_target_names_the_required_package() {
        let text = describe_error("SHINKI_EMU_CORE_PACKAGE_TARGET: windows aarch64");
        assert_eq!(text.code, "SHINKI_EMU_CORE_PACKAGE_TARGET");
        assert!(text.detail.contains("Windows ARM64"));
        if cfg!(all(windows, target_arch = "x86_64")) {
            assert!(text.detail.contains("Windows x86_64"));
        }
    }

    #[test]
    fn describe_error_uses_first_line_without_code() {
        let text = describe_error("扫描失败\n原因");
        assert_eq!(text.title, "扫描失败");
        assert_eq!(text.detail, "原因");
        assert_eq!(text.code, "");
    }
}
