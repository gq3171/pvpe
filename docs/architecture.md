# PVPE 架构与工程约定

## 分层边界

- `src/core`：可单元测试的纯规则与持久化模型，不依赖 Bevy。
- `src/net`：TCP 会话、版本握手和长度前缀 JSON 分帧。
- `src/app`：Bevy 状态机、UI、输入、音频与战斗演出。

规则应优先进入 `core`；`app` 负责把输入翻译成规则调用并呈现结果。联网采用主机权威模型：Guest 只提交输入，Host 计算结果并发送 `BattleSnapshot`。协议字段发生不兼容变化时必须递增 `PROTOCOL_VERSION`。

## 状态流

单机：`MainMenu → StageSelect → CharacterSelect → WordPackSelect → InBattle → Result`。

联机：`MainMenu → Lobby → (Host: WordPackSelect | Guest: GuestWait) → InBattle → Result`。

断线事件只允许上报一次。Guest 断线返回主菜单；Host 返回大厅并继续监听新的连接。

## 联机同步范围

版本 2 快照同步基础战斗状态、角色、能量、超必杀以及结构化 `BattleEvent`。客机不得通过解析本地化反馈文案推断规则结果。错词只写入答错玩家自己的本地错词本。

格挡挑战需要双方并发输入和独立计时，目前明确限定为单机机制；若未来开放联机格挡，应增加独立的协议命令和主机计时器，不能复用普通答题提交。

## 本地数据

Windows 数据位于 `%LOCALAPPDATA%/pvpe/`，macOS 数据位于
`~/Library/Application Support/pvpe/`：

- `player_profile.json`
- `player_stats.json`
- `campaign_progress.json`
- `wrong_book.json`
- `wordpacks/`

## 质量门禁

提交前必须通过：

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo check --release
```

Bevy 系统签名天然包含较多系统参数和复杂 `Query` 类型，入口文件仅对 `too_many_arguments` 与 `type_complexity` 两项 Clippy 阈值作了带注释的项目级豁免；其他警告均按错误处理。

## 发布

Windows 便携包使用：

```powershell
powershell -ExecutionPolicy Bypass -File scripts\package-release.ps1
```

脚本会排除素材下载缓存 `assets/_dl`，并生成 ZIP、启动脚本及桌面快捷方式辅助脚本。

macOS `.app` 发布包在 macOS 主机使用：

```bash
./scripts/package-release-macos.sh
```

推送 `v*` 标签后，GitHub Actions 会分别构建 Windows x64、macOS arm64
和 macOS Intel 包，并将 ZIP 与 SHA-256 校验文件附加到 GitHub Release。
