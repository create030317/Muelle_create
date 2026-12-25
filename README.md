<div align="center">
  
<img width="50%" height="617" alt="77b5777d-673c-4f5a-86d0-add3f9eb9087" src="https://github.com/user-attachments/assets/f35f4e8a-b0e3-404a-9f08-52dc8670ccde" />

### A lightweight, macOS-inspired dock for Windows 10 and 11

  Muelle replaces the Windows taskbar with a customizable dock and an optional
  macOS-style menu bar.

  **English** · [Español](README.es.md) · [Français](README.fr.md) · [فارسی](README.fa.md) · [Deutsch](README.de.md)

</div>

<img width="1500" height="436" alt="Frame 1116606780" src="https://github.com/user-attachments/assets/3c91b488-214d-453d-a8c2-a9e0dc7f245e" />

<img width="1000" height="259" alt="ezgif-6345057d171e16ef" src="https://github.com/user-attachments/assets/e5b2ce63-cec1-4d1d-8ef1-a4fa1c668c40" />

| Clawd Pet | Genie Effect on Minimize |
| :---: | :---: |
| ![GIF showing mascot the Dock and Menu Bar](https://github.com/user-attachments/assets/580b235e-6141-493a-a333-8f2b96f3acca) | ![GIF showing a window minimizing into the Dock with the Genie effect](https://github.com/user-attachments/assets/878503a8-7286-445d-826b-41c18da013bc) |
| **Usage preview** | **Usage detail** |
| ![GIF showing the Dock and Menu Bar automatically hiding and reappearing](https://github.com/user-attachments/assets/60a8f7c0-20fc-429b-977f-d5b4b7d97d88) | ![GIF showing a window minimizing into the Dock with the Genie effect](https://github.com/user-attachments/assets/fbf21cf6-c1c0-4173-9d68-ae883f0d2a45) |

## 本仓库相比官方原版新增的功能（Muelle_create）

> **项目出处与许可**：本仓库基于开源项目 [crafter-station/Muelle](https://github.com/crafter-station/Muelle)（MIT 许可证，本地对比基点提交 `633943a`）二次开发。原项目的 `LICENSE` 与版权声明均完整保留，下方原版英文 README 内容保持原样。
> 为方便对照与审阅，相对原版基点的全部定制已合并为 **1 笔提交**放在基点之上；本仓库的 `upstream` 远端保留指向官方仓库，方便后续同步或对比。

以下是相对官方原版新增或改进的功能一览：

### 1. 多显示器 Dock 独立定制与运行栏同步修复

- **每块显示器独立的固定列表**：每个 Dock 不再只是主屏列表的子集，而是拥有自己独立的固定应用列表与分隔符；支持直接把应用图标拖到另一块屏幕的 Dock 上固定到该屏列表，副屏 Dock 也能独立接收文件拖放。
- **跨屏图标与配置持久化**：按屏固定列表独立持久化并自动规范化（去重、清理连续或首尾分隔符）；跨屏图标画刷统一准备与保留，修复副屏独有的固定应用图标因缓存回收而变成空白槽的问题。
- **点击运行图标行为对齐主屏**：在副屏 Dock 点击一个已在主屏运行的应用图标时，正常执行最小化 / 还原，而不是误启动一个新实例；运行栏图标顺序保持稳定，不再随窗口焦点切换或 Z 序变化而乱跳。
- **运行指示灯跨屏同步**：图标下方的运行小圆点按“应用是否在运行”判断（与 Windows 任务栏一致），在所有显示该应用图标的 Dock 上同步点亮；应用组内任一应用运行即视为组运行中。
- **最小化窗口归属不丢失**：最小化窗口归属于“显示其应用图标的 Dock”。即使窗口所在显示器的固定列表里没有该应用，也能从显示其图标的 Dock 正常找回还原，不会误开新窗口。
- **副屏交互完整性**：分组图标、右键菜单、组内点击、窗口预览、拖放目标与放置反馈在副屏镜像 Dock 上均按正确窗口集合处理。

### 2. Genie 动画与玻璃外观细节

- **飞行动画中途反向**：最小化或还原的飞行途中点击窗口，动画会在当前位置直接折返飞向另一端，不再忽略中途点击。
- **动画时钟同步**：修正飞行时钟与合成器关键帧进度不同步导致短行程动画提前结束、窗口被截断的问题，并保留异常超时保护。
- **玻璃跟随光带**：玻璃质感增加跟随鼠标的高光亮带，同时移除了残留的扫光动画。

### 3. 智能隐藏、唤出与多屏联动

- **按各屏最前窗口智能隐藏**：每块屏幕根据本屏最前方窗口是否遮挡来判断 Dock 是否隐藏；当桌面处于前台时保留所有 Dock 不自动收起。
- **停留边缘唤出并立即放大**：隐藏的 Dock 可通过把鼠标停留在它原来占据的边缘条带处唤出，出现后立刻按指针位置开始放大。
- **多屏滑出距离一致**：副屏镜像 Dock 与主屏按相同的隐藏距离滑出 / 收回，不再只偏移 1 像素。

### 4. 菜单栏「显示桌面」小方块按钮（带并行飞回动画）

- **替换原小组件按钮**：把菜单栏原“小组件”位置改为 Windows 风格的**显示桌面小方块**图标（主屏和副屏菜单栏同步生效）。
- **纯点击切换，零键盘注入**：没有鼠标悬停预览，也绝不模拟或长按任何键盘按键（避免模拟 `Win+,` 造成修饰键卡死、键盘输入串快捷键）。第一次点击把所有可见窗口收起显示桌面，再点一次让所有窗口回来。
- **自研多窗口并行还原动画**（`apps/dock/src/app/show_desktop_wave.rs`）：
  - 不赌系统过渡动画（Muelle 开启 Genie 时会关闭窗口的 DWM 过渡，直接 `SW_RESTORE` 只会“闪一下”点亮）。改为给每个最小化窗口注册 **DWM 实时缩略图**（不截屏拼贴、最小化状态也有画面、不受遮挡影响）。
  - 所有缩略图**同时**从各自 Dock 图标槽位沿缓动曲线与小弧线放大飞回原位，并按从底到顶轻微错峰展开，呈现“一层层回到桌面”的效果；落点按 DWM 源尺寸和不可见边框内边距精确对齐，普通窗口回精确原位、最大化窗口回最大化、贴靠半屏窗口回半屏位置，多显示器各自飞回所在屏幕。
  - 为防 DWM 缩略图过多掉帧，单波最多并行 16 个缩略图飞行，超出部分直接恢复兜底，保证一个窗口都不落下。
- **无闪断的“静态定格交接”**：
  - Muelle 源码注释（`flight.rs` issue #120）指出：应用恢复后的约 **50–150ms** 内会先画出一帧空白（如资源管理器），而实时缩略图会跟着源窗口一起变空白。
  - 因此本实现分两阶段交接：先让所有缩略图在真窗口保持最小化时飞完落地并停稳；再**每台显示器只做一次屏幕读取**，在内存里裁出每个窗口落点的全分辨率静态图，用 `UpdateLayeredWindow` 压成独立分层覆盖层盖在原位。
  - 静态覆盖层就位后撤掉实时缩略图，用不抢前台的 `SW_SHOWNOACTIVATE` 在覆盖层底下恢复所有真实窗口，并保持覆盖 **280ms** 跨过空白帧期；期间在覆盖层掩护下一次性完成原 Z 序排列与最前窗口聚焦，最后**同一帧**撤掉所有覆盖层，露出已经画好内容的真窗口。
- **可随时中断恢复**：飞回途中再点一下按钮会立即把所有剩余窗口完整放回并收尾，不会留下卡在半路或仍最小化的窗口；若恢复前用户手动还原过某个窗口，下一次点击视为新一轮“全部收起”。

### 5. 壁纸库扩充（24 张 → 38 张）

- **新增 14 张高清 macOS 桌面图片**（编号 25–38，统一处理为 **5120×2880** 分辨率）：
  - macOS 官方风格壁纸：Big Sur Color Day / Night、Ventura 浅色 / 深色、Sonoma 浅色 / 深色、Sequoia 浅色 / 深色；
  - 桌面图片：Abstract Shapes、Desert、Rolling Waves、Wave、Lake、Foggy Forest。
- **设置中心完整接入**：内置预览缩略图、目录与 SHA-256 完整性清单、9 种界面语言显示名同步补齐，已缓存壁纸可直接离线选用；原 24 张壁纸完全未改动。
- **来源与版权说明**：新增壁纸收集自公开仓库 [LAYTAT/macOS-Wallpapers](https://github.com/LAYTAT/macOS-Wallpapers)，具体文件名、大小与哈希逐张记录于 [`apps/settings/wallpapers/SOURCES.md`](apps/settings/wallpapers/SOURCES.md)。壁纸画面的版权属于 **Apple**（不属于本仓库代码的 MIT 许可证），公开分发或再打包时请注意这一点。

---

## Features

- Glass-style dock with smooth, cursor-based icon magnification.
- Choose the dock's screen edge in Settings → Dock → *Position on screen*:
  left, bottom, or right. Bottom is the default.
- In Settings → Dock → *Apps shown*, show all displays' running apps or only
  this display's. Pinned apps stay available on every Dock.
- Launch, pin, reorder, and manage apps, including recent apps and open windows.
- Group pinned apps into a single dock icon: drop one app onto another, click
  the group to fan its apps out, and drag one out of the fan to take it back.
- Hover over a running app to show live, titled previews of its windows
  (Settings → Windows shows them for every app, only for apps with several
  windows, or never); hover a preview to inspect the window at full size without activating it;
  click a preview to switch to that window. Scroll over the previews for more
  windows, or press Escape to dismiss it.
- Minimized windows fold into their app's icon with the Genie effect; turn on
  Settings → Windows → *Show minimized windows* to keep them as live thumbnails
  on the right side of the dock instead.
- Click the app already in front to minimize it, as on the Windows taskbar.
- Right-click an app to see its jump list, with icons, as on the Windows
  taskbar: pinned and recent items, the app's own categories and its tasks.
- Drag and drop files onto apps, Downloads, or the Recycle Bin.
- An optional clock at the end of the dock, beside the weather: the time and
  a short date in your regional format. Turn it on in Settings → Dock; drag it
  along the dock to put it before or after the weather.
- A shortcuts folder at the right of the dock: its contents open as a menu,
  with a submenu for each folder inside, like a Windows 10 taskbar toolbar.
- Dock and menu bar visibility: always visible, automatic, or intelligent
  (hidden only while the active window reaches under them).
- Appearance: follow Windows, or pick Light, Dark, Frosted glass, Clear or
  Liquid Glass; plus a wallpaper gallery with optional automatic changes.
  Previews are bundled; originals download once and Windows handles rotation offline.
- An optional system monitor in the menu bar: CPU, memory and network speed.
- A search window, opened with Win+S or the menu bar's Search button. Win+S
  replaces Windows Search in Spotlight and Both styles; Launchpad-only leaves
  Windows Search available:
  apps, Windows settings, files by name and by content (through the Windows
  Search index), a calculator, web and keyword searches, and offline
  definitions. Chips, or Ctrl+1 to Ctrl+4, narrow the results to one category.
  It follows the dock's theme and language; configure it, or turn
  it off, in Settings → Search. Definitions are English only and need the
  [WordNet 3.1](https://wordnet.princeton.edu/) dictionary: from a copy of
  this repository, run `scripts\Get-Dictionary.ps1` once.
- Optional music bars follow recent levels of the default audio output; no
  audio capture, and no sampling while paused, hidden or muted.
- A pixel-art mascot for moments worth it: AI plans, the battery, the network,
  the recycle bin and a daily hello. Santa is the default; Claude's crab, a cat,
  a fox, a capybara, a mochi and a girl remain available. Saved choices are kept;
  an optional break reminder is off by default.
- Optional battery levels for compatible connected mice and headsets. Enable
  Settings → Menu bar → *Show accessory battery*; it is off by default.
- A top menu bar with the app in front, clock, network, volume and battery, the
  input language, microphone/camera in use, the hidden tray icons, plus
  the Search and Task View buttons if enabled on the Windows taskbar. The
  Widgets button is off by default and can be enabled in Settings. With more
  than one display, each display shows the bar.
  Promoted tray icons use Windows' cached images and may not reflect live
  animations or speaking/mute states; the hidden-icons flyout remains native.
- A hollow circle before the app's name that opens a menu like macOS's Apple
  menu: about this PC, settings, recent apps, Force Quit, sleep, restart, shut
  down, lock and sign out, asking first before anything that can lose work.
  The ring fills as the menu springs out of it. It can be Windows' logo or your
  own picture instead: PNG (best, transparent), ICO, JPG or BMP; square, 32 to
  1024 pixels, up to 1 MB. Settings → Menu bar turns it off, or only its menu
  or its movement.
- A curved island in the menu bar for usage limits from Claude Code, Codex,
  OpenCode Go, Z.ai GLM Coding Plan, Gemini CLI, and Antigravity. Z.ai shows
  its 5-hour and weekly limits; Gemini Pro and Flash quotas appear separately
  when available.
  Claude uses its Code sign-in, with a local Desktop fallback when account and
  organization can be verified and its saved quota is at most 20 minutes old.
  A web-only sign-in is not read.
- A shelf on the island: drop files on the menu bar to keep a copy, then drag
  them into any app. Up to 512 MB per file; it empties when Muelle quits.
- Separate Settings app with live changes and a configurable Genie animation.
  Thirteen languages: English, Spanish, French, German, Simplified Chinese, Hindi,
  Arabic, Bengali, Portuguese, Russian, Korean, Persian and Turkish. Pick a language or follow Windows automatically.

The Genie effect is **on by default** and can be turned off in Settings → Windows.
While enabled, Muelle temporarily disables Windows window transitions for
tracked windows so its minimize animation can run; those transitions are
restored when Muelle exits.

## Install

**[Download Muelle-Setup.exe](https://github.com/crafter-station/Muelle/releases/latest/download/Muelle-Setup.exe)**
(Windows 10 version 1903 or later, or Windows 11; 64-bit) or pick a version from
[Releases](https://github.com/crafter-station/Muelle/releases).

1. Run `Muelle-Setup.exe`. It installs for your user only: no administrator
   rights, no wizard, about two seconds.
2. Muelle is new, so Windows SmartScreen may not recognize it yet and say it
   protected your PC. Choose **More info → Run anyway**. See the
   [code-signing policy](https://muelle.crafter.run/code-signing-policy).
3. Open **Muelle** from the Start menu, then choose **Dock** to
   personalize the dock and top menu bar.

## Try it on Windows

### Prerequisites

- Windows 10 (version 1903 or later) or Windows 11. On Windows 10, Muelle uses
  the system host backdrop blur when Windows Transparency effects are on and
  falls back to solid panels otherwise.
- Rust with the MSVC toolchain and Visual Studio C++ Build Tools
- Node.js and pnpm

### Run the dock

From the repository root:

```powershell
cargo run -p muelle
```

The dock hides the taskbar while it is running. Press **Ctrl+C** in the
terminal to exit; Muelle should restore the taskbar automatically. If you need
to restore it manually:

```powershell
cargo run -p muelle -- --restore
```

### Run Settings

Keep the dock running, open a second terminal, and run:

```powershell
cd apps\settings
pnpm install
pnpm tauri dev
```

This opens the native Settings window. Frontend changes hot-reload; after
changing the Rust backend, restart `tauri dev`. Settings changes are applied to
the running dock.

## Build and test

See [CONTRIBUTING.md](CONTRIBUTING.md) for contribution requirements and PR evidence.

From the repository root:

```powershell
cargo fmt --all -- --check
cargo test --workspace --locked
```

To build the Settings frontend:

```powershell
cd apps\settings
pnpm build
```

## Project layout

| Path | Purpose |
|---|---|
| `apps/dock` | Native Windows dock |
| `apps/settings` | Tauri desktop settings app |
| `crates/muelle-core` | Platform-independent layout and animation logic |
| `crates/muelle-shell` | Windows shell integration |
| `crates/muelle-config` | Shared settings and persistence |
| `crates/muelle-search` | Search window, run by the dock as a process of its own |
| `muelle` | Astro website |

## Privacy

Muelle collects no data, has no telemetry and never sends anything to the
project. Its network features are optional:

- **Updates:** Settings asks GitHub Releases for a newer version when it
  opens, and once a day, a couple of minutes after you turn on the computer,
  Muelle does the same in the background and installs what it finds. Turn off
  the installing in Settings → System
  → *Install updates automatically*, or everything with *Check for updates
  automatically*.
- **AI provider usage:** while a supported client is running, Muelle reads its
  existing local sign-in and asks that provider for available plan limits
  every five minutes while visible, or when you press Refresh. For Gemini CLI
  and Antigravity, Gemini Pro and Flash quotas are shown separately when
  available; Antigravity is queried through its local service. Credentials stay
  in memory and are never stored by Muelle.
  Claude Desktop's optional fallback reads only local account metadata and
  saved quota observations; it never decrypts Desktop credentials or adds HTTP
  requests. Missing, ambiguous or expired observations are not displayed.
  For Z.ai Coding Plan, Muelle reads
  the key from OpenCode's local `auth.json` or `ZAI_API_KEY` /
  `ZHIPU_API_KEY`, then sends it to Z.ai's quota service. Turn usage queries
  off in Settings → Menu bar → *Show AI provider usage*.

- **Weather:** when enabled, approximate Windows coordinates are sent to
  Open-Meteo for a cached forecast (every 30 minutes while visible, or 60 in
  energy saver). Settings resolves the current device's city through
  BigDataCloud after Windows location consent, caching the name at the same
  approximate coordinates. No IP fallback is used. BigDataCloud may use
  anonymous location/IP pairings to improve its geolocation data. Manual city
  search uses Open-Meteo only when submitted. Turning weather off stops these
  requests.

Weather data: [Open-Meteo](https://open-meteo.com/) · location search:
[GeoNames](https://www.geonames.org/) via Open-Meteo ·
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
Temperatures are rounded and hourly values grouped for display.
Automatic city names: [BigDataCloud](https://www.bigdatacloud.com/docs/free-api/free-reverse-geocode-to-city-api).

Search happens on your PC: what you type is not sent anywhere, and a web search
opens your browser only when you choose that result. What you open from it is
remembered in `%APPDATA%\Muelle\search-history.tsv` to rank it higher; turn that
off, or clear it, in Settings → Search.

Details: [muelle.crafter.run/privacy](https://muelle.crafter.run/privacy).
