# PVPE 工作交接（2026-07-10）

明天在另一台机器上继续**体验打磨**时，请先读本文。

---

## 1. 项目是什么

**PVPE · 单词拳皇**：给小朋友背英语单词用的对战游戏。

- 画面目标：街机拳皇风格（目前是色块 UI 占位）
- 玩法：看中文 → 输入英文 → 正确出招扣血，错误换手
- 模式：单机闯关 + 局域网双人对决（无中央服务器）
- 技术：Rust + **Bevy 0.15**（2D/UI 特性裁剪，兼容较老 Intel Mac）

仓库：`http://s1.oriz.cc:8000/yiye/pvpe.git`

---

## 2. 当前完成度

| 模块 | 状态 | 说明 |
|------|------|------|
| 核心对战逻辑 `src/core` | ✅ | 词库、提交判定、HP、连对连攻、AI |
| 单机闯关 5 关 | ✅ | `src/core/campaign.rs` + 选关 UI |
| 词库 JSON | ✅ | `assets/wordpacks/*.json` |
| 本局词量调节 | ✅ | 词库选择界面 |
| 局域网联机 | ✅ 功能可用 | Host 权威 TCP，端口默认 **7600** |
| 美术/动画/音效 | ❌ 待打磨 | 色块角色、无音效 |
| 大厅 UX | ⚠️ 可用但粗糙 | 按钮偏多，流程可再简化 |
| 公网联机 | ❌ 不做 / 以后可选中继 | 当前仅 LAN / 本机 127.0.0.1 |

**策略约定（与用户一致）**：先功能完整，再细细打磨。功能侧基本齐，下一步以体验为主。

---

## 3. 新机器环境准备

```bash
git clone http://s1.oriz.cc:8000/yiye/pvpe.git
cd pvpe

# Rust stable（edition 2024，需较新 toolchain，本机曾用 1.97）
rustc --version
cargo --version

# 中文字体（不入库；gitignore 了 GameFont.ttf）
mkdir -p assets/fonts
# macOS 示例：
cp "/System/Library/Fonts/Supplemental/Arial Unicode.ttf" assets/fonts/GameFont.ttf
# Windows 可放任意支持中文的 .ttf，命名为 GameFont.ttf

cargo test
cargo run
```

### 注意

1. **不要用 Bevy 0.19 除非确认 GPU 支持 Metal 3.2+**  
   本项目因旧 Intel Iris 卡在 Metal 3.1，已锁在 **Bevy 0.15**，且只开 2D/UI 相关 feature（见 `Cargo.toml`）。
2. 首次 `cargo build` / `cargo run` 会较久（编 Bevy）。
3. 资源路径：`main.rs` 用 `CARGO_MANIFEST_DIR/assets`，`cargo run` 与直接跑 binary 均可。

---

## 4. 怎么玩（验收功能）

### 单机

1. **单机闯关** → 选关 → 选词库 / 调词量 → 开始  
2. 输入英文 + **Enter**；正确连攻，错误换手，电脑会还击  
3. 赢了可点「下一关」

### 双人局域网

1. **主机**：双人对决 → 创建房间 → **开始监听** → 记下 `IP:7600`  
2. **客机**：加入 → 键盘输入地址 → **连接主机**  
3. 主机见已连接 → **主机：选词开打** → 选词 → 开始  
4. 主机 P1，客机 P2  

同机自测：开两个 `cargo run`，客机连 `127.0.0.1:7600`。

---

## 5. 代码地图（打磨时改哪里）

```
src/
  main.rs              # 入口、窗口、assets 路径
  core/                # 纯逻辑，无 Bevy，可单测
    battle.rs          # 对战状态机、snapshot
    words.rs           # 词库加载
    ai.rs              # 单机 AI
    campaign.rs        # 闯关关卡参数
  net/                 # 局域网
    protocol.rs        # ClientMsg / HostMsg JSON
    transport.rs       # 长度前缀帧
    session.rs         # Host/Guest 后台线程 + channel
  app/                 # Bevy UI 与流程
    menu.rs            # 主菜单
    stage_select.rs    # 选关
    wordpack_ui.rs     # 词库 / 开打
    lobby.rs           # 联机大厅 + 客机等待
    battle_view.rs     # 战斗画面、输入、联机 poll
    result.rs          # 结算
    theme.rs           # 颜色与布局常量
    resources.rs       # ActiveBattle / NetSession 等
    states.rs          # AppState
assets/
  wordpacks/demo.json
  fonts/GameFont.ttf   # 本地自备，不提交
```

### 关键约定

| 改动类型 | 优先改 |
|----------|--------|
| 出招/扣血/换手规则 | `core/battle.rs` |
| 关卡难度 | `core/campaign.rs` |
| 联机协议 | `net/protocol.rs` + session |
| 颜色字号布局 | `app/theme.rs` + 各 UI 文件 |
| 战斗输入与表现 | `app/battle_view.rs` |

**原则**：规则继续放在 `core`，方便测；Bevy 只做输入、渲染、网络桥接。

---

## 6. 联机设计要点（别踩坑）

- **无中央服务器**；Host 权威 `BattleState`，Guest 只持 `BattleSnapshot`（不含英文答案）。
- 协议版本：`PROTOCOL_VERSION = 1`（不兼容时 Hello 会拒）。
- 默认端口：`DEFAULT_PORT = 7600`。
- `NetHandle` 里 `Receiver` 用 `Mutex` 包了一层，才能进 Bevy `Resource`（需 `Sync`）。
- 断线：战斗内会提示；回主菜单会 `remove_resource::<NetSession>`。

---

## 7. 建议的「明天打磨」优先级

按体验收益排序，任选推进即可：

1. **大厅流程简化**  
   合并按钮（创建即监听、连接成功自动跳转），少一步误点。
2. **战斗可读性**  
   更大中文/输入字号、对错颜色闪、连击提示、血条动画。
3. **角色与招式**  
   最少 4 态：idle / attack / hit / win-lose（像素素材即可）。
4. **音效**  
   提交正确/错误/受击/胜负（Bevy audio feature 需加回 `Cargo.toml` 时注意包体与编译）。
5. **词库体验**  
   更多词包、或简单「从文件导入」说明；可选正确率统计。
6. **联机体验**  
   断开重连提示、主机踢人、准备状态；暂不碰公网。

非目标（除非明确要求）：重写引擎版本、加账号系统、中央匹配服。

---

## 8. 已知问题 / 技术债

1. 大厅 UI 按钮偏多，状态文案依赖手动点流程。  
2. Guest 受击闪红依赖 feedback 字符串里是否含 `P1`/`P2`，较脆。  
3. 联机无自动化集成测试（只有 `core` 单测 8 个）。  
4. 字体未进仓库，新机器必配 `assets/fonts/GameFont.ttf`。  
5. 多线程网络 + Bevy 主线程 poll，极端断线时个别 channel 错误仅日志/文案。  
6. `edition = "2024"`，旧 Rust 可能编不过，请升级 toolchain。

---

## 9. 常用命令

```bash
cargo test          # 逻辑单测
cargo run           # 启动游戏
cargo build --release   # 发布构建（另一台机器可用来给小朋友试）
```

双人同机：

```bash
# 终端 1
cargo run
# 终端 2
cargo run
# 客机连 127.0.0.1:7600
```

---

## 10. 交接检查清单（开干前 5 分钟）

- [ ] `git pull` 最新  
- [ ] 已放置 `assets/fonts/GameFont.ttf`  
- [ ] `cargo test` 全绿  
- [ ] `cargo run` 能进主菜单、中文不乱码  
- [ ] 单机打完一局  
- [ ]（可选）双进程联机一局  

---

## 11. 会话上下文摘要

- 产品决策：Bevy 2D、整词 Enter 提交、连对连攻、LAN Host–Guest、桌面 Win/macOS。  
- 曾尝试 Bevy 0.19，本机 Metal 3.2 着色器失败，回退 0.15 + 裁剪 feature。  
- 用户明确：**先功能后打磨**；本次 push 后换机器继续打磨。

有问题优先看 `README.md` + 本文；协议与状态机以 `src/core/battle.rs`、`src/net/protocol.rs` 为准。

—— 交接完毕，晚安。
