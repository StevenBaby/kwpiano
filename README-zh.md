# kwpiano

[English](README.md) | 简体中文

kwpiano 是一个面向 Windows 与 Linux 的钢琴演奏与练习工具：打开即弹，支持电脑键盘、MIDI 键盘和鼠标演奏，内置物理建模钢琴，也能加载 VST 插件与系统音源。

![screenshots](./assets/screenshots/screenshots2.png)

## 亮点

- **即开即弹**：首次启动默认使用 Nocturne · Concert Grand 物理建模三角钢琴。
- **多种演奏方式**：电脑键盘、MIDI 键盘、屏幕键帽、88 键钢琴（支持鼠标点击与拖动滑奏）。
- **双内置引擎**：
  - **Nocturne**：物理建模三角钢琴，提供 Concert Grand、Studio Grand、Warm Grand 等出厂音色，以及 11 项音色宏控制（明亮度、触键动态、余音、共鸣、顶盖、空间感等）。
  - **Prelude**：轻量合成引擎，包含三角钢琴、立式钢琴、电钢琴、马林巴、八音盒、管风琴、弦乐、铺底、主音等音色。
- **用户引擎模型**：在 Prelude / Nocturne 引擎窗口中可以把调好的音色保存为自定义引擎，支持载入、保存、另存为和清除。
- **VST 插件音源**：支持 VST3、VST2 64 位和 VST2 32 位乐器插件，内置插件管理器、插件编辑器、插件状态自动保存与恢复。管理器提供「收藏」和「最近」页签：每个收藏可保存多套独立命名状态（支持重命名、复制、拖动排序、移除单个/全部），最近按「插件 + 状态」分别记录，常规列表直接加载时不带状态且不会覆盖已保存的收藏/最近状态；插件分组默认折叠，并记住当前顶层页签和分组页签。音色菜单也提供收藏/最近子菜单，重命名状态显示为 `插件名 (状态名)`。
- **系统音源**：支持 Microsoft GS Wavetable Synth。
- **自由键位**：电脑键盘 104 键 / 61 键两种视觉布局，左右手分区演奏；可导入 kwpiano `.map` 映射（兼容 FreePiano 格式），并在界面中可视化编辑键位、通道、力度、八度、曲调和特殊功能。曲调选择以 C 为中心提供 15 个调（`C# F# B E A D G C F Bb Eb Ab Db Gb Cb`，升号在左、降号在右），音符与和弦音名按所选调号拼写；右键「键盘映射」可恢复默认映射（自定义用户映射时不可用），恢复默认同时把曲调重置为 C。
- **歌曲播放与录音**：支持播放 FreePiano `.fpm` 和标准 MIDI `.mid` / `.midi` 文件；支持录音并保存为 `.fpm`；带进度条、暂停/继续、跳转、循环播放、0.5×–2× 倍速播放、最近文件与关闭文件。支持把 `.fpm` / `.mid` / `.midi`（或 `.map` 键盘映射）文件直接拖到主窗口打开。双击进度条上方信息行可编辑 MIDI 文件信息（标题、Key + 大调/小调、速度、拍号），改主调/调号会同步 `1=…` 与钢琴键并移调播放/导出，且可把元数据写回 `.mid` 文件（移调同时固化到音符）。
- **无需 ffmpeg 的歌曲导出**：右键「文件 → 导出…」支持 MIDI / MP3 / WAV / MP4。内置 LAME（MP3）与 OpenH264 + FDK-AAC + MP4 封装（MP4）编码器开箱即用；检测到 ffmpeg 时可选 FFmpeg 编码器，并启用 NVENC / QSV / AMF 硬件加速。
- **离线视频与 VST 渲染**：MP4 导出使用 GPU 离屏逐帧渲染完整界面，支持 12–60fps（含 23.976）、最高 4K，可配置视频码率、音轨、采样率、音频码率与倍速；当前 VST 乐器（VST3 / VST2 64 位 / VST2 32 位）按当前插件状态离线渲染。
- **渲染显卡控制**：主界面可选择自动或指定检测到的 GPU；MP4 导出还能单独选择渲染 GPU，无需重启程序。
- **界面友好**：暗色/亮色主题、全屏按钮、中文/English 切换、可调界面缩放（自动或 75%–200% 手动比例，设置和对话框同步缩放）、可调画质、活动音符淡出时间、延音按钮闪烁提示、窗口状态记忆、最大化启动无闪屏、最小化到托盘。默认单实例运行：再次启动会激活已有窗口；可在设置中开启「允许运行多个实例」。
- **内置本地 MCP 服务与 AI Agent 控制**：内置本地 HTTP JSON-RPC 服务、浏览器 Dashboard、token 鉴权和 200+ 工具，覆盖电脑键盘/MIDI 演奏、FPM/MIDI 歌曲播放与录音、设置、键盘映射、VST、导出、截图和运行诊断（含 `file_drop`、`midi_info_get` / `midi_info_set`、`song_meta_save` 等）。**默认关闭**，在「功能设置 → 高级 → MCP」中启用后立即生效；提供中/英文大模型文档和可复制提示词。
- **低延迟音频**：支持 WASAPI 系统共享、WASAPI 独占和 ASIO 输出；仓库同时包含 Linux 后端（ALSA / PulseAudio / PipeWire、ALSA sequencer MIDI、X11 / Wayland 与 evdev 键盘）。
- **便携使用**：配置、键位映射、用户引擎、歌曲目录、日志等默认保存在程序目录；程序目录不可写时自动使用 `%APPDATA%\kwpiano`（Linux 下使用 XDG 目录）。

## 快速上手

1. 运行 `dist\kwpiano-latest.exe`。
2. 直接用电脑键盘、MIDI 键盘或鼠标演奏；屏幕上的钢琴键盘和键帽会实时高亮。
3. 右键主界面，或按 `Ctrl+,` 打开「功能设置」，切换音频输出、MIDI 输入、音源、键盘布局、语言和界面选项。
4. 顶栏走带按钮可打开文件、录音、播放/暂停、停止和循环播放；支持 `.fpm`、`.mid`、`.midi`，也可以把文件直接拖到主窗口打开。
5. 要导出歌曲，右键主界面选择 **文件 → 导出…**，选择 MIDI / MP3 / WAV / MP4 并在导出对话框中设置参数。
6. 要让大模型/Agent 控制 kwpiano，打开 **功能设置 → 高级 → MCP**，勾选「启用 MCP 服务」（默认关闭），然后复制提示词或 Dashboard 链接。

## 默认电脑键盘操作

- 主键区（Z / A / Q / 数字行）= 左手演奏区域
- 方向键、小键盘和编辑键区 = 右手演奏区域
- `F3` / `F4`：曲调（Key）降 / 升半音
- `F5` / `F6`：左手八度降 / 升
- `F7` / `F8`：右手八度降 / 升
- `F9` / `F10`：左手力度减 / 加
- `F11` / `F12`：右手力度减 / 加
- `Esc`：按住延音（踏板），也可点击底部 `Sustain` 开关锁定延音

以上键位可在右键「键盘映射」中切换内置映射、载入自定义 `.map` 或直接编辑。

## 界面与演奏

- **顶部状态栏**：显示当前音源、MIDI 输入、音量、主题切换和全屏按钮。
- **演奏卡片**：显示最近弹奏的音符、当前按住的音符和和弦（音名与和弦按所选调号拼写）、左右电平、复音数、延音状态，以及当前标准音与律制。
- **电脑键盘布局**：104 键全尺寸或 61 键紧凑布局，键帽显示音名或简谱唱名，只高亮实际按下的键。
- **88 键钢琴键盘**：支持 2D 平面与 3D 俯视视图，按音高高亮，松开但被延音保持的音符会缓慢淡出。
- **底部状态栏**：可快速切换唱名法、曲调（按五度圈顺序）、左右手力度、左右手八度和 Sustain 锁定。

## 音色与引擎

- **Nocturne** 基于开源项目 [Unsampled](https://github.com/mgth/unsampled-piano) 的物理建模钢琴实现，上游项目许可证请查看其仓库。
- 顶部「音色 / Sound」菜单可切换内置音源、系统音源和 VST 插件。
- 右键「音色 / Sound」或设置中可分别打开：
  - **Prelude 引擎设置**
  - **Nocturne 引擎设置**
- Prelude / Nocturne 窗口支持载入、保存、另存为、清除用户引擎模型；用户模型保存在程序目录的 `engine` 文件夹中。
- VST 插件管理器支持扫描标准 VST3/VST2 目录、添加自定义扫描目录、搜索与折叠分组，以及打开插件编辑器。可在「收藏」中为同一乐器保存多套命名状态（重命名、复制、拖动排序、移除单个/全部），在「最近」中回到之前加载过的插件与状态组合；从常规插件列表加载时总是使用全新状态，不会覆盖已保存的状态。管理器会记住当前顶层页签和分组页签。
- 「功能设置 → 引擎」中的标准音（A4）与律制作用于内置的 Prelude 与 Nocturne 引擎。VST 插件和系统 GS 音源使用各自固定的调音；使用这些音源时，演奏卡片会显示默认的 A4 = 440 Hz / 十二平均律，而不是内置引擎的自定义设置。

## 歌曲播放与录音

- 打开 `.fpm`、`.mid`、`.midi` 文件即可播放。
- 录音文件保存为 `.fpm`，可在下次运行时直接播放。
- 支持暂停/继续、拖动进度跳转、循环播放、自动记住上次打开文件夹。
- FPM 文件内嵌键盘映射和设置组：打开/重新打开 `.fpm` 会把文件内嵌 keymap 和初始设置组（曲调、力度、左右手八度）应用到当前实时键盘；从头重新播放或拖动进度条跳转**不会**刷新键盘布局。
- FPM 播放途中可以实时修改曲调、力度、键盘映射和分组设置：修改会作用于实时电脑键盘演奏和 FPM 播放，同时 FPM 仍使用原来记录的物理按键位置与高亮。FPM 中的设置组切换（包括右 Ctrl 等分组切换键绑定）会在播放时解析并应用；调号半音遵循 FreePiano 的 `-4..+7` 有符号范围。
- MIDI 播放移调跟随底部曲调选择（`1=…`）：打开 MIDI 文件会把调号主音应用到曲调显示和钢琴键标签；修改曲调会移调 MIDI 音符，播放、离线视频/音频导出和 MIDI 导出都会生效。双击进度条上方的信息行可打开 **MIDI 文件信息** 对话框，编辑标题、调号（Key + 大调/小调）、速度、拍号；改 Key 会同步底部 `1=…` 与钢琴键并移调播放/导出，大调/小调只是元数据标注。改速度立即影响当前播放，用走带栏保存按钮可把元数据/速度表写回 `.mid` 文件（并把 Key 移调写入音符）。
- 「文件」菜单保留最近播放、播放上次、关闭文件等常用操作。

## 歌曲导出

- 右键主界面选择 **文件 → 导出…**，支持 MIDI / MP3 / WAV / MP4。
- **MP3 / WAV / MP4**：使用当前音源（内置引擎或当前 VST 乐器）离线渲染音频。GS Wavetable Synth 不支持离线渲染，会自动回退到内置引擎并提示。
- **MP4**：GPU 离屏逐帧渲染完整界面，分辨率覆盖 1280×720 至 3840×2160，帧率支持 12 / 15 / 23.976 / 24 / 25 / 30 / 48 / 50 / 60 fps，可配置视频码率、是否导出音轨、采样率与音频码率。
- **编码器**：默认使用内置编码器，不需要安装额外工具——MP3 使用 LAME，MP4 使用 OpenH264 + FDK-AAC + MP4 封装。检测到 ffmpeg 时会出现 FFmpeg 编码器选项，可选硬件加速（NVENC / QSV / AMF）或 CPU 编码。
- **导出渲染显卡**：可单独选择 MP4 帧渲染所用显卡（跟随主窗口 / 指定具体 GPU / 兼容模式 DX12），不影响主窗口渲染设置。
- **导出倍速**：0.5× / 0.75× / 1× / 1.25× / 1.5× / 2×，与主界面播放倍速同步；导出音频、视频时长和离线 UI 时间线同步缩放。
- **导出对话框**：高度自动适配、格式标签本地化、输出路径选择、每次点击「开始」检测输出文件并确认覆盖、可选「文件存在时自动覆盖」（默认关闭）、显示渲染 fps / 倍速与剩余时间、支持取消；取消或失败不会破坏原目标文件（成功后原子替换）。
- **文件设置**：可在「功能设置 → 文件」配置打开文件后自动播放、最近文件以及「工具栏按钮」显示。

## MCP 服务与 AI Agent

- 本地 MCP 服务**默认关闭**。在「功能设置 → 高级 → MCP」勾选「启用 MCP 服务」即可立即启动/停止（无需重启）；可配置 host、端口和访问 token，并支持重新生成 token。默认端点：`http://127.0.0.1:47650/mcp`。
- 所有 HTTP 路由（Dashboard、`/api/*`、`/mcp`）都要求 token：可用 `?token=`、`X-KWPIANO-Token` 请求头或 `Authorization: Bearer`；缺失或错误返回 HTTP 403。设置里的 Dashboard 和提示词链接会自动带上 token。
- 浏览器 Dashboard（状态、配置、日志、演奏面板、文档）：`http://127.0.0.1:47650/?token=<token>`。
- 中英文大模型文档：英文索引 `GET /api/docs/en/index`，中文索引 `GET /api/docs/index`（也可读 MCP 资源 `kwpiano://docs/en/index`、`kwpiano://docs/index`）；`docs_get` 工具支持 `lang: "en" | "zh"`。设置页提供可复制的大模型提示词，只需指向文档索引。
- 工具覆盖 MIDI/电脑键盘模拟、文件拖放打开（`file_drop`）、FPM/MIDI 歌曲走带/录音/元数据与 `midi_info_get` / `midi_info_set` / `song_meta_save`、设置/主题/语言、通道配色、键盘映射绑定/编辑/恢复默认（`keymap_reset`）、VST 管理器、导出、截图和运行诊断。
- 服务代码由默认启用的 Cargo feature `mcp` 控制；使用 `--no-default-features --features serde` 构建可从可执行文件中排除 MCP。

## 从源码构建

### Windows

需要 Rust 稳定工具链（MSVC）和 Visual Studio C++ 构建工具。

- 完整 release 构建（主程序 + 32 位 VST2 host）：`powershell -NoProfile -ExecutionPolicy Bypass -File build.ps1`
- 开发快速构建（`fast` profile）：`powershell -NoProfile -ExecutionPolicy Bypass -File build.ps1 -Fast`

产物位于 `dist\`：`kwpiano-v<version>.exe`、`kwpiano-latest.exe`、`kwpiano-vst2-host32-v<version>.exe`。

### Linux

仓库包含 Linux 后端，可用 Cargo 构建（需要 Rust 工具链及系统 ALSA、X11/Wayland 等开发库）。使用构建脚本可在 `dist/` 生成带版本号的产物：

- 完整 release 构建：`./build-linux.sh` → `dist/kwpiano-v<version>` 与 `dist/kwpiano-latest`
- 开发快速构建（`fast` profile）：`./build-linux.sh --fast` → 只更新 `dist/kwpiano-latest`

也可以直接使用 Cargo 构建（`cargo build --release` / `cargo build --profile fast`），产物位于 `target/release/kwpiano` 或 `target/fast/kwpiano`。Windows 的 32 位 VST2 host 辅助程序不随 Linux 构建产出。

## 系统要求

- Windows 10 / 11（64 位）；Linux 后端需要 X11 或 Wayland 桌面及 ALSA / PulseAudio / PipeWire 音频环境
- 支持 WASAPI 的声卡；使用 ASIO 时需要相应 ASIO 驱动；Linux 使用 ALSA / PulseAudio / PipeWire
- 导出 MP3 / MP4 无需安装外部编码器（内置 LAME / OpenH264 + FDK-AAC）；FFmpeg 为可选项，安装后可使用 FFmpeg 编码器与硬件加速
- 使用 VST2 32 位插件时需要 `kwpiano-vst2-host32-v*.exe` 与主程序放在同一目录（仅 Windows）；版本号可以与主程序不同，程序会优先使用匹配当前版本的文件，否则自动查找任意 `kwpiano-vst2-host32-v*.exe` 或旧文件名 `kwpiano-vst2-host32.exe`；没有该辅助程序也不影响其他音源和功能
- VST 插件为第三方软件，其使用与授权以其各自许可证为准

## 致谢

- 感谢 [FreePiano](https://freepiano.tiwb.com/en/) 提供的电脑键盘演奏方式以及 `.fpm` / `.map` 文件格式。
- **Nocturne** 基于 [Unsampled](https://github.com/mgth/unsampled-piano) 实现，感谢 Unsampled 作者开源其物理建模钢琴工作。

## 许可证

本项目采用 MIT License，详见 `LICENSE`。
