# X网盘播放器

一个基于夸克网盘的跨端媒体库播放器。自动扫描网盘中的视频与图片，按文件夹归类为专辑，生成封面，并使用 libmpv（Windows）/ ExoPlayer（Android TV）进行原画与多档画质播放。

## 功能特性

### 媒体库
- **自动扫描**：增量/全量刷新，遍历夸克网盘全部目录，视频与图片分开入库
- **文件夹专辑**：严格按网盘父目录划分专辑；专辑标题取目录名，剧集标题"第N集"；发布标签自动清洗
- **封面生成**：内置 FFmpeg 自动截帧（转码流不可用自动回退原画），失败可手动补生成
- **最近观看**：记录播放进度，支持秒级续播
- **图片查看**：5892+ 张图片懒加载缩略图，大/小缩略图与列表三档视图切换

### 播放器（Windows 桌面）
- **原画 + 多档画质**：自动枚举 4K/2K/超清/高清/标清/流畅转码流与原画，控制条一键切换，切换保留进度/倍速/暂停状态
- **加载速度显示**：画面卡顿缓冲时，画面正中央实时显示当前下载速度（MB/s）
- **多源自动回退**：原画失败自动切转码，逐源尝试直到可用，保留当前进度
- **MPV 内核**：libmpv 原生窗口渲染，硬件解码，进度/倍速/音量/快进快退
- **无边框窗口**：标题栏拖拽移动，边缘缩放，播放器界面同样支持拖拽

### 播放器（Android TV）
- ExoPlayer 播放，遥控器全键盘导航
- OK 长按 / 菜单键循环切换画质；缓冲时居中显示实时网速
- 生成封面在扫描完成后自动进行

### 快捷键（Windows 播放页）
| 按键 | 功能 |
| ---- | ---- |
| 空格 | 播放/暂停 |
| ← / → | 快退 / 快进 5 秒 |
| ↑ / ↓ | 音量加减 |
| Esc | 退出播放 |

### 图片查看器快捷键
| 按键 | 功能 |
| ---- | ---- |
| ← / → | 上一张 / 下一张 |
| + / - | 放大 / 缩小 |
| 0 | 复位缩放 |
| 滚轮 | 缩放 |
| 双击 | 复位缩放 |
| Esc | 返回列表 |

## 项目结构

```
x-cloud-player/
├── core/                  # 共享 Rust 核心（夸克 API、扫描分类、SQLite、封面）
│   ├── src/quark/         # 夸克接口：扫码登录、播放地址、下载直链
│   ├── src/classify.rs    # 专辑归类与标题清洗
│   ├── src/library.rs     # 扫描编排（增量/全量）
│   └── src/db.rs          # SQLite 存储与迁移
├── src/                   # Vue3 + TypeScript 前端（桌面与 TV 共用逻辑）
├── src-tauri/             # Tauri 2 Windows 壳 + libmpv 集成
├── android-tv/            # Android TV Kotlin 壳（JNI 调用 core）
├── dist-windows/          # Windows NSIS 安装包产物
└── dist-android/          # Android TV APK 产物
```

## 安装

### Windows

1. 从 [GitHub Releases](../../releases) 下载 `XCloudPlayer_0.1.0_x64-setup.exe`
2. 双击安装（如遇 SmartScreen 提示，点击"仍要运行"——安装包未经微软商店签名）
3. 启动后扫码登录夸克账号，点击"刷新网盘"开始扫描

系统要求：Windows 10/11 x64；WebView2 Runtime（Win11 内置，Win10 安装器会自动装）。

### macOS（Apple Silicon / Intel）

1. 从 [GitHub Releases](../../releases) 下载对应架构的 `XCloudPlayer_0.1.0_aarch64-apple-darwin.dmg`（M1/M2/M3/M4）或 `..._x86_64-apple-darwin.dmg`（Intel）
2. 打开 DMG，将应用拖入"应用程序"文件夹
3. 首次打开若提示"无法验证开发者"：右键点击应用 → 打开，或到 **系统设置 → 隐私与安全性** 允许打开（应用未经公证签名）
4. 数据目录：`~/Library/Application Support/XCloudPlayer`

> **macOS 版功能说明**：媒体库扫描、专辑归类、封面生成与图片查看器完整可用；视频播放依赖 libmpv 窗口嵌入方案，目前仅在 Windows 与 Android TV 端提供，macOS 端播放会给出明确提示，后续版本考虑接入。

### Android TV（电视）

方式一：U 盘安装（推荐）
1. 从 GitHub Releases 下载 `XCloudPlayer_0.1.0_arm64-v8a.apk` 复制到 U 盘
2. U 盘插入电视/盒子 USB 口
3. 用电视自带文件管理器打开 APK 安装；若提示"禁止安装未知来源"，到 **设置 → 安全与限制 → 未知来源** 允许对应文件管理器
4. 打开应用，用手机浏览器访问电视上显示的登录页地址扫码（或使用遥控器操作）

方式二：ADB 安装（电视开启 ADB 调试后）
```powershell
adb connect <电视IP>:5555
adb install -r XCloudPlayer_0.1.0_arm64-v8a.apk
```

> 安卓电视端要求 arm64 设备、Android 7.0+。登录二维码在电视端放大显示，手机夸克 App 扫码即可。

## 使用指南

1. **扫码登录**：首页点击"登录"，手机夸克 App 扫码确认；Cookie 本地加密存储，重启免登录
2. **扫描媒体库**：启动后自动增量刷新；右上角"刷新网盘"可手动增量/全量刷新
3. **播放视频**：打开专辑 → 选择剧集；控制条可切画质、倍速、音量；播放进度自动保存
4. **查看图片**：首页切到"图片"页签；三种视图可切换；点击进入全屏查看器
5. **补生成封面**：设置 → 补生成封面（每次批量重试失败项）

## 从源码构建

### 环境要求
- Node.js 18+、Rust stable（MSVC toolchain）、Windows 上构建桌面端
- Android 端额外需要：Android SDK + NDK、JDK 17、Rust `aarch64-linux-android` target
- Rust target：`rustup target add aarch64-linux-android`

### Windows 桌面端
```powershell
npm install
npm run package        # 产物在 dist-windows/
```

### Android TV 端
```powershell
$env:JAVA_HOME = "C:\Program Files\Microsoft\jdk-17.0.21.103-hotspot"  # 按实际 JDK 17 路径调整
npm run package:android   # 产物在 dist-android/
```

### 仅调试运行
```powershell
npm run tauri dev      # 桌面端调试
```

### macOS 构建说明
`.app/.dmg` 只能在 macOS 上打包（需 Xcode 工具链）。本仓库自带 GitHub Actions 工作流
`.github/workflows/build-macos.yml`：推送 `v*` 标签或在 Actions 页手动触发
（勾选"上传到 Release"），即可在 `macos-latest` runner 上构建 Apple Silicon 与
Intel 两个 DMG 并自动附加到 Release。

## 技术说明

- **Windows 播放链路**：Tauri/WebView2 渲染 UI，libmpv 以 `wid` 原生子窗口嵌在 WebView 之下方、视频区域之上，播放时提升 Z 序避免被 Chromium D3D 子窗口遮挡；缓冲状态与网速经 mpv OSD `show-text` 显示在画面正中
- **TV 播放链路**：Kotlin ExoPlayer 直接消费 `player.play_catalog` 返回的播放源列表，JVM 侧经 JNI 调用共享 Rust core 完成登录与目录扫描
- **画质目录**：`video_list` 接口收集全部转码流（4k>2k>super>high>normal>low），原画走 download 直链；`PlayCatalog{current, sources}` 一次下发全部可选项
- **数据库**：SQLite 单文件（`%LOCALAPPDATA%\XCloudPlayer\library.db`），`PRAGMA user_version` 管理迁移；封面与图片缓存在同目录 `cache/` 下
- **日志**：`%LOCALAPPDATA%\XCloudPlayer\logs\xcp_YYYY-MM-DD.log`

## 常见问题（FAQ）

**Q: 视频播放失败/打开报错？**
A: 依次检查：
1. 网络是否能正常访问夸克网盘。部分企业/校园网会拦截网盘域名（DNS 重定向到拦截页、替换 TLS 证书）。应用已内置 TLS 校验放宽与多源自动回退，但仍需网络本身放行 `drive.quark.cn` 与 `*.pds.quark.cn`
2. iPhone 相册备份的 `.MOV` 视频在夸克通常没有转码流，只能走原画直链，对网络要求更高
3. 在应用日志中搜索 `Encountered error` 或 `封面生成失败` 定位具体错误

**Q: 封面一直是灰的？**
A: 封面生成依赖 CDN 直链下载截帧，网络拦截期间会批量失败。网络恢复后进入 **设置 → 补生成封面** 批量重试。

**Q: 扫码后一直转圈？**
A: 二维码 5 分钟过期，重新点登录刷新；确认手机夸克 App 已登录同一账号。

**Q: 电视安装 APK 提示解析失败？**
A: 确认设备是 arm64 架构且 Android 7.0+；安装包约 9MB，需完整下载（检查文件大小是否为 0 或截断）。

**Q: 想彻底重置媒体库？**
A: 关闭应用后删除 `%LOCALAPPDATA%\XCloudPlayer\library.db`，重新扫描即可（不影响登录状态）。

## 免责声明

本项目为个人学习用途，通过非官方接口访问夸克网盘，接口随官方调整可能失效；请遵守夸克用户协议，勿用于违规内容的传播。
