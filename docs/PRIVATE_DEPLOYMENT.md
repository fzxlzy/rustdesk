# 私有化部署方案：单个 API 地址 + 登录下发连接配置

适用版本：客户端 `rustdesk` 1.5.5、服务端 `rustdesk-server` 1.1.17（含本项目新增的账号/地址簿 API）。

## 1. 目标与最终形态

| 目标 | 做法 |
|---|---|
| 账号、地址簿、设备登记、心跳全部走自建服务 | 服务端 `21114` 实现 Pro 的 API 契约（已完成） |
| 不连官方 ID/中继服务器 | 编译期只注入 `api-server`；私有构建在登录前不启动任何 rendezvous 连接（已完成） |
| 不请求官方 API 与版本检查 | 删除 `admin.rustdesk.com` 回落、禁用 `check_software_update`（已完成） |
| UI 不出现官方外链/Web 控制台入口 | 外链收敛为常量 + 私有构建下 no-op（已完成） |
| **客户端只固化一个 API 地址** | `private_config.rs` 只锁 `api-server`；hbbs/relay/key 全部由登录响应下发（本次） |
| 组织成员零配置 | 安装后只需输账号密码（已完成） |
| 服务端配置极简 | `rustdesk-utils init` 一条命令；Docker 无需设置 `KEY` 或额外的下发地址 |

**最终形态**：分发包里只有「组织 API 地址」这一个值；成员安装 → 账号密码登录 → 服务端在登录响应里把 hbbs 公钥、ID 服务器、中继服务器一起交给客户端 → 客户端一次写入三个选项并立即重连 → 地址簿显示本账号下所有登录过的机器 → 点击免密直连。全程没有「填 ID 服务器 / 复制 Key」的步骤，也没有任何到 `*.rustdesk.com` 的请求。之后换服务器、换密钥都只在服务端改，不用重新打包客户端。

## 2. 官方依赖盘点（改造前）

| 位置 | 行为 | 是否主动请求 |
|---|---|---|
| `hbb_common/config.rs:120` `RENDEZVOUS_SERVERS = ["rs-ny.rustdesk.com"]` | 无自定义服务器时的默认 ID 服务器 | 是 |
| `hbb_common/config.rs:121` `RS_PUB_KEY` | 未配置 key 时的官方 rendezvous 公钥 | 是（校验用） |
| `src/common.rs` `get_api_server_()` 末行 `https://admin.rustdesk.com` | 无自定义服务器时的 API 回落 | 是 |
| `src/common.rs` `do_check_software_update()` → `https://api.rustdesk.com/version/latest` | 启动时版本检查（默认开） | 是 |
| `flutter/lib/**` 约 15 处 `https://rustdesk.com/...` | 文档/隐私/下载/定价/Powered by 链接 | 用户点击才打开 |
| `src/lang/*.rs`、`src/ui/*.tis` 中的文档链接 | 翻译文案 / 已废弃 Sciter UI | 否（仅文案） |
| `flutter/lib/common/widgets/address_book.dart`、`peer_tab_page.dart` | "打开 Web 控制台"入口 | 用户点击才打开 |
| `custom_server.rs` 的官方签名公钥、`custom.txt` 签名校验 | 自定义客户端生成器 | 否（本地解析） |

另外，客户端用 `is_public()`（域名是否为 `rustdesk.com`）做行为分支：**非官方服务器时**才会启用 `/api/heartbeat`、`/api/audit/:typ`、`/api/switch-grant`、raw TCP proxy，并把 `enable-udp-punch` / `enable-ipv6-punch` / `enable-webrtc` 默认置为 `N`。前者自建 API 已全部覆盖；后者会把流量推向中继，已修复。

## 3. 收口点设计

不逐处硬删官方常量（diff 巨大、升级必冲突），而是**在少数收口点注入**：

1. `src/private_config.rs`（唯一配置源）
   - **唯一必填** `SERVER_HOST`（API 主机）；`API_SERVER` 可选覆盖完整 API URL。
   - `apply()` **只**把 `api-server` 写入 `config::OVERWRITE_SETTINGS`（`Config::get_option` 的最高优先级内存层，`is_option_can_save` 拒绝持久化同 key，设置界面改不动）。
   - `custom-rendezvous-server` / `relay-server` / `key` **刻意不锁**：`OVERWRITE_SETTINGS` 里的 key 会被 `is_option_can_save` 拒绝落盘，锁了就写不进登录下发的值。`EXE_RENDEZVOUS_SERVER` 也留空，因为它优先于 `custom-rendezvous-server`。
   - `restore_p2p_defaults()` 写 `DEFAULT_LOCAL_SETTINGS`，把三个打洞开关默认恢复为 `Y`。
2. `src/common.rs::global_init()` 最早调用 `private_config::apply()`，覆盖所有平台/进程类型。
3. `src/rendezvous_mediator.rs::start_all()`：私有构建下若 `custom-rendezvous-server` 为空则**不启动任何连接**，避免回落 `hbb_common` 的官方 `RENDEZVOUS_SERVERS`。登录写入该选项后 `CheckIfRestart` 调用 `restart()` 立即中断重试等待。
4. `src/common.rs::get_api_server_()` 末行增加私有构建显式守卫，回落改为空串；`check_software_update()` 私有构建直接返回。
5. `src/common.rs::get_key()` 私有构建下**不再回落 `RS_PUB_KEY`**：登录前没有 key 就返回空串，避免用官方公钥加密注册消息（自建 hbbs 解不开）。
6. `src/ipc.rs::CheckIfRestart` 增加 `key` 与 `relay-server` 监控（原本已有 `rendezvous_servers`）：登录写入后立即 `RendezvousMediator::restart()`。
7. `flutter/lib/private_config.dart` 集中品牌 URL 与 `applyPrivateServerConfig()`；`common.dart` 新增 `launchExternal` / `launchExternalString`，私有构建下 no-op。
8. `address_book.dart`、`peer_tab_page.dart`：私有构建下隐藏无用的 Web 控制台入口；`api_server_warning.dart` 保留明文 HTTP 警告，私有化部署同样必须使用 HTTPS。

**无需修改 `hbb_common` 子模块**：官方常量在私有构建下不可达（登录前无连接，登录后由下发地址覆盖）。

## 4. 配置简化：只有一条命令

```
python private_build.py --host rd.example.com
# 可选：--brand "组织名" --api https://...
# 复位：python private_build.py --reset
```

`--host` 是唯一必填项。脚本同步写入 `src/private_config.rs` 与 `flutter/lib/private_config.dart`，人不需要手动编辑任何配置。派生规则：

- API 地址 = `http://<host>:21114`（`RENDEZVOUS_PORT - 2`），是**编译期唯一固化**的值
- 注册页 = `<api>/register`
- 品牌外链全部置空，`kBrandName` 换成组织名
- **hbbs 地址、中继地址、公钥都不进安装包**：由 `/api/login`（和 `/api/currentUser`）下发

服务端侧：`rustdesk-utils init [用户名] [密码]` 一条命令生成 `api_secret.key` 并创建首个账号（省略密码则生成随机密码只打印一次）；已有账号时自动跳过。Docker 部署**不需要设置 `KEY`**；下发的 hbbs/中继地址默认从 `RELAY`（即 `hbbs -r`）推导，通常无需任何额外配置。

## 5. 登录下发连接配置：完整链路

这是本次改造的核心，替代原来「编译期把服务器地址和公钥写进客户端」：

```
客户端启动
  └─ global_init → private_config::apply()  只注入 api-server
       ├─ API 地址 = http://<host>:21114（唯一固化值）
       ├─ 无 custom-rendezvous-server → start_all() 不启动任何连接，不回落官方服务器
       ├─ 无 key：get_key() 返回空串，不回落 RS_PUB_KEY
       └─ 用户在 UI 输入账号密码
            ↓ POST /api/login (username, password, id, uuid, deviceInfo)
hbbs 侧 API (21114)
  ├─ bcrypt 校验账号 → 签发 JWT（30 天）
  ├─ register_api_device() 把本机 id/uuid 登记到该账号
  └─ 响应额外字段（由 server_settings() 解析）:
       { key: <id_ed25519.pub 内容>,
         rendezvous_server: "rd.example.com",     ← custom-rendezvous-server
         relay_server: "rd.example.com:21117" }    ← relay-server
            ↓
Dart: LoginResponse → applyPrivateServerConfig()
  └─ bind.mainSetOptions(json: {...})  一次写入三个选项
       ├─ IPC → 主进程 Config::set_options() 落盘
       └─ ipc::CheckIfRestart 检测 rendezvous_servers / key / relay-server 变化
            → RendezvousMediator::restart()（中断重试等待，立即重连）
            ↓
客户端用新地址+新 key 注册到 hbbs；地址簿 /api/ab/peers 返回本账号全部设备
```

关键实现点：

| 端 | 文件 | 作用 |
|---|---|---|
| 服务端 | `src/main.rs` | 复用 `RendezvousServer::get_server_sk()` 解析出 hbbs 实际使用的公钥，传给 `api::start()` |
| 服务端 | `src/api.rs` | `ApiState` 的 `server_key` / `rendezvous_server` / `relay_server`；`server_settings()` 从 `API_RENDEZVOUS_SERVER`、`API_RELAY_SERVER` 取值并回落到 `-r`/`RELAY`；`ok_with_server()` 合并到 `/api/login`、`/api/register`、`/api/currentUser` |
| 服务端 | `docs/environment-variables.md`、`docker-compose.yml` | 两个可选环境变量与从 `RELAY` 推导的规则 |
| 客户端 Dart | `common/hbbs/hbbs.dart` | `LoginResponse` 增加 `key` / `rendezvous_server` / `relay_server`（上游响应无这些字段，忽略即可） |
| 客户端 Dart | `private_config.dart` | `applyPrivateServerConfig()` 用一次 `mainSetOptions` 写入三个选项 |
| 客户端 Dart | `models/user_model.dart` | 登录成功与会话恢复（`refreshCurrentUser`）两处调用 |
| 客户端 Rust | `private_config.rs` / `rendezvous_mediator.rs` / `common.rs` / `ipc.rs` | 只锁 `api-server`；登录前不连官方；不回落官方公钥；变化立即重连 |

由此带来的性质：

- **换服务器 / 换密钥都是纯服务端动作**：改 `RELAY` 或 `API_RENDEZVOUS_SERVER` / `API_RELAY_SERVER`、替换 `id_ed25519`，重启服务端后客户端在下次登录或会话恢复时自动适配，无需重新打包/分发客户端。
- **只有登录过的机器才在列表里，也才可被打洞/中继**：未登录时客户端既不连官方、也没有正确的 hbbs 地址和公钥，本机尚未注册；这与「获取当前账号所登录的所有机器」的语义一致。
- **下发只发生在已认证接口**：`/api/login` 成功后、`/api/currentUser` 带有效 token 时，以及邀请码校验通过的 `/api/register`。公钥本身不是秘密（用于加密而非认证），但纳入账号体系管理更一致。
- **会话恢复也下发**：token 持久化在本地时，客户端启动走 `/api/currentUser`，同样会刷新三个值，因此长期不重新登录的客户端也能跟上服务端变更。
- **服务端没配 `RELAY` 也能接入**：`server_settings()` 解析不到主机时，响应里**省略**这两个字段（不下发空串），`private_config.dart` 从编译期固化的 `api-server` 推导同一主机的 hbbs（21116）与 relay（21117）。这样「只配置一个域名」才真正成立；若下发了空串，Dart 会跳过写入，`start_all` 的私有守卫就永远不发起连接，表现为底部一直「正在接入 RustDesk 网络」且地址簿设备全部离线。`GET /api/health` 会回显实际下发的三个值，便于一条 curl 核对。
- 服务端 `Verify server` 的 HTTPS 冒烟测试已断言登录、会话恢复、注册三个响应中的 `key` / `rendezvous_server` / `relay_server`，以及 `/api/health` 的回显。

## 6. 部署步骤

### 6.1 服务端

```
# 1. 编译（在 Linux 上；SMB 共享上需 CARGO_TARGET_DIR 指向本地磁盘）
cargo build --release

# 2. 一条命令初始化（rustdesk-utils 是编译产物，不在 PATH，需带路径）
./target/release/rustdesk-utils init admin '强密码'

# 3. 启动（API 自动在 PORT-2 = 21114 上随 hbbs 拉起）
# 生产环境使用受客户端信任的证书；不要在生产中关闭证书校验。
API_TLS_CERT=/etc/rustdesk/tls/fullchain.pem \
API_TLS_KEY=/etc/rustdesk/tls/privkey.pem \
hbbs -r <host>:21117
hbbr
```

`hbbs` 启动时会自动生成 `id_ed25519` / `id_ed25519.pub`（工作目录内），`main.rs` 把 `id_ed25519.pub` 的内容交给 API 用于下发。**不要给 `hbbs -k` 传公钥字符串**：`-k` 接受私钥（或 `KEY` 环境变量），留空/`-` 表示自动生成。若手动设置 `KEY`，必须给 `hbbs`、`hbbr` 填同一个私钥，且 API 会从 `get_arg("key")` 读到同样的值，保证下发一致。

登录下发的两个地址由 `hbbs -r <host>:21117` 推导：`rendezvous_server` 取其 host 部分，`relay_server` 取完整值，因此上面的启动命令已足够。若 hbbs/hbbr 不在同一主机或不用默认端口，再显式指定：

```bash
API_RENDEZVOUS_SERVER=id.example.com:21116 \
API_RELAY_SERVER=relay.example.com:21117 \
hbbs -r relay.example.com:21117
```

不设置任何一项时两个字段为空，客户端保持已有的值（首次登录仍建议至少配置 `RELAY`）。

Docker 方式：

```
# 把 release 的 hbbs / hbbr / rustdesk-utils 复制到 docker/rootfs/usr/bin/
# Dockerfile 里是 COPY rootfs /，所以构建上下文必须是 docker/ 目录
docker build -f docker/Dockerfile -t rustdesk-server-private:local docker
docker compose up -d
docker compose exec -w /data hbbs rustdesk-utils init admin '强密码'
# KEY 留空即可，公私钥由 /data 卷自动生成并持久化
```

`rustdesk-utils` **不是系统命令**，是 `cargo build --release` 或服务端 Release tar 包里的二进制，裸机执行要用 `./target/release/rustdesk-utils ...`（或先 `install -m 755 ... /usr/local/bin/`），直接敲 `rustdesk-utils` 会报 `command not found`；Docker 镜像只有在构建前把二进制放进 `docker/rootfs/usr/bin/` 才带它。**更省事的首次建号方式**：在 compose 的 hbbs `environment` 里临时加 `API_ADMIN_PASSWORD`（可选 `API_ADMIN_USER`），`docker compose up -d` 后自动创建首个管理员账号，随后删掉该变量并 `docker compose up -d` 重建；之后所有账号管理都在 `http(s)://<host>:21114/admin` 后台完成，完全不需要 CLI。

`docker-compose.yml` 已改为本地镜像、加入 `21114` 映射、数据卷 `./data:/data`（与 Dockerfile 的 `WORKDIR /data`、s6 脚本的 `cd /data` 一致），`build.context` 为 `./docker` 以匹配 `COPY rootfs /`。**`id_ed25519`、`id_ed25519.pub`、`api_secret.key`、`db_v2.sqlite3` 都在这个卷里，必须一起备份**；丢失 `id_ed25519` 会导致密钥轮换（客户端下次登录自动适配），丢失 `api_secret.key` 会使所有 token 失效。

### 6.2 客户端

```
python private_build.py --host rd.example.com --api https://rd.example.com:21114 --brand "我的组织"
python build.py --flutter --no-drm
```

打包分发给成员即可，无需任何后续配置。（`build.py` 内部已使用 `--release` 构建 Rust 侧，`--no-drm` 可省去 libdrmtap 的额外依赖。）

### 6.3 选择系统编译安装包（GitHub Actions）

客户端仓库只保留两个可见工作流：`Verify client`（编译验证）和 `Build client`（出包），外加被二者复用的 `bridge.yml`（`workflow_call`，不会出现在手动运行列表）。上游那些全平台巨型流水线、nightly / tag / PR 检查工作流已从仓库移除，因此不会再自动触发、产生启动失败记录或消耗额度。

`Build client` 是唯一打包入口，手动触发时用 4 个勾选项选择本次要构建的系统（默认全选）：

| 勾选项 | Runner | 产物 |
| --- | --- | --- |
| `build_linux` | ubuntu-22.04 | `rustdesk-*.deb` |
| `build_windows` | windows-2022 | `rustdesk-windows-x64.zip` |
| `build_macos` | macos-14 | `rustdesk-macos-arm64.zip` |
| `build_android` | ubuntu-22.04 | `rustdesk-android-arm64.apk`（单 arm64 架构） |

其余输入：`server_host`（必填，本次编译注入的唯一固化值 —— API 地址；hbbs/relay/key 仍由登录下发）、`brand`（可选，只影响移动端设置页「关于」里的品牌文字，不改应用名/窗口标题/桌面 UI）、`tag`（可选）。**配置在编译前由 `private_build.py --host` 注入到 runner 工作区，不需要改仓库源码**。一次 dispatch 只生成一次 bridge，选中的平台并行构建；最后有一个 `publish` job 汇总所有安装包，用 `softprops/action-gh-release` **一次性发布 Release**（避免并行 job 抢建同名 Release）。各平台产物同时也上传为 artifact。

`tag` 留空时会自动递增版本号：`Resolve release tag` 步骤用 `gh api` 读取已发布 Release 的所有 `vX.Y.Z` tag，按数值排序取最大的并把 patch +1（`v1.0.0` → `v1.0.1`，避免 `v1.0.9` 与 `v1.0.10` 的字典序问题）；仓库还没有任何语义版本 Release 时从 `v1.0.0` 开始，发布为正式版（非 prerelease）。需要指定版本时手填 `tag` 覆盖，填 `private-latest` 则沿用旧的滚动预发布行为。GitHub 的 `workflow_dispatch` 表单 `default` 只能是静态值、无法调用 API 预填，所以把「自动 +1」放在运行时计算，效果等同且无需人工输入。

日常只看 `Verify client` 与服务端 `Verify server`；`Build client` 只在需要出安装包时手动运行。首次使用建议只勾 `build_linux` 跑通，再逐个加入其余平台（各平台的 SDK/vcpkg triplet 不同，需要按 Actions 实际日志微调）。

### 6.4 创建账户渠道

私有构建下登录框会多出「创建账号」入口（`private_config.dart` 的 `kRegisterUrl`，由 `private_build.py --host` / `--api` 推导为 `<api>/register`）。它打开的是**自己服务器**上的注册页，不受私有构建「禁止外链」的限制。

服务端需要设置邀请码才会开放注册，默认关闭：

```bash
# hbbs 环境变量（docker-compose.yml 里也有注释示例）
API_REGISTER_TOKEN=join-my-org
```

成员访问 `https://rd.example.com:21114/register`，填写用户名、密码（≥8 位）、确认密码和邀请码即可开户，创建的是普通账号（`is_admin = false`）。也可以直接在客户端登录框点「创建账号」跳转。另有两条管理侧渠道：

```bash
rustdesk-utils adduser alice '强密码'   # 创建
rustdesk-utils listusers                # 查看
rustdesk-utils passwd alice '新密码'    # 改密
rustdesk-utils init [用户名] [密码]     # 首次部署一次性初始化
```

Docker 部署时用 `docker exec -w /data hbbs rustdesk-utils adduser ...`（`rustdesk-utils` 读 `DB_URL`，需与 hbbs 指向同一个 `/data` 数据库）。注册接口按来源 IP 限速（5 次失败 / 5 分钟），校验用户名格式、密码长度与重名；删除或轮换 `API_REGISTER_TOKEN` 即关闭渠道。服务端的 `Verify server` 工作流已把这个渠道纳入 HTTPS 冒烟测试。

### 6.5 私有构建的首页：登录即入口

私有构建（`kPrivateBuild = true`）下，首页左栏**保留本机 ID 板**（含设置入口），但隐藏一次性密码板和「Your Desktop」提示；启动即弹出登录框，未登录时不能关闭，会话失效或登出会自动再次弹出。右侧「输入远程 ID」连接框保留，用于地址簿之外的直连。

保留 ID 板的原因很实际：地址簿 `/api/ab/peers` 返回的 `id` 正是本机 RustDesk ID，成员需要拿首页的 ID 去对照才能区分当前设备；ID 本身也不能从协议层删除，点击设备靠它寻址、免密 hash 也挂在它上面。客户端编译期只固化 `api-server`，登录成功后才写入 `custom-rendezvous-server` / `relay-server` / `key` 并向 hbbs 注册、持有 ID，所以「登录即入口」与「登录后下发」正好衔接。

服务端的「组」标签页会固定请求 `/api/device-group/accessible`、`/api/users`、`/api/peers`；这三条已由自建 API 返回与地址簿同构的 JSON（设备组恒为空，用户/设备按同样权限可见），避免 404 空响应被 Dart 当成 JSON 解析而报 `FormatException`。

### 6.6 服务端管理后台：权限与设备分配

浏览器打开 `https://rd.example.com:21114/admin`，用**管理员账号**（`rustdesk-utils init` 或 `API_ADMIN_PASSWORD` 创建的首个账号）登录。它同样由 hbbs 自身提供，不需要额外服务、端口或环境变量，复用已有的 TLS、登录限速和 token 撤销机制。

权限只有两档，和客户端地址簿直接对应：

| 角色 | 客户端地址簿 | 后台 |
|---|---|---|
| 普通账号 | 只能看到分配给自己的设备 | `/api/admin/*` 返回 403 |
| 管理员 | **组织内全部设备**（拥有所有权限） | 完整管理 |

所以「给某个账户所有权限」就是把该账号设为管理员：它的客户端地址簿自动列出所有 PC，无需逐台分配。后台页面可以：

- 查看全部账号（角色、设备数）和已登录过的所有机器（RustDesk ID、名称、系统、归属账号、在线状态、最后在线、是否记住密码）；
- 创建账号、改密码 / 显示名、授予或撤销管理员、强制下线（清空该账号所有 token）、删除账号；
- 把任意设备**自由分配**给任意账号，改别名 / 备注，或移除设备记录（设备下次登录会自动重新登记，不会永久丢失）。

安全约束：管理员不能删除自己、不能撤销自己的管理员角色、不能删掉最后一个管理员；所有管理接口每次请求都重新校验 `is_admin`，仅打开 HTML 页面不获得任何权限。接口清单见服务端 `docs/environment-variables.md` 的 Administration console 小节；`Verify server` 工作流已把后台页面、403 拦截、提权、设备分配、强制下线和删除纳入 HTTPS 冒烟测试。

### 6.7 自定义设备 ID（纯数字）

上游开源 hbbs 对 TCP `RegisterPk`（即「更改 ID」请求）直接返回 `NOT_SUPPORT`，因为自定义 ID 属于 Pro 功能；同时 upstream `hbb_common::is_valid_custom_id` 要求 ID 以字母开头。私有化版本已打通这条链路：

| 端 | 改动 |
|---|---|
| 客户端 Dart | `changeIdDialog()` 在私有构建下把规则换成「仅允许数字 + 长度 6-16」，输入框直接限制只能输数字，提示文案用 `id_change_tip_private` |
| 客户端 Rust | `ui_interface::change_id_shared_()` 私有构建下改用 `private_config::is_valid_private_id()`，绕开未改动的 hbb_common submodule |
| 服务端 | `rendezvous_server.rs::handle_tcp` 的 `RegisterPk` 分支由 `NOT_SUPPORT` 改为 `handle_register_pk_tcp()`：纯数字格式校验 → 用 `old_id` 的机器 uuid 验明身份 → 新 ID 冲突检查 → 同步更新内存 peer map、`peer` 表和 `api_device` 表 |

因此成员可以在「设置 → 网络 → 更改 ID」里指定 6-16 位纯数字 ID，便于在地址簿里区分设备；改 ID 时后台地址簿记录会一并迁移，不会残留一条离线的旧 ID。失败时服务端返回 `INVALID_ID_FORMAT` / `ID_EXISTS` / `UUID_MISMATCH`，客户端会显示对应提示。注意纯数字 ID 与 RustDesk 自动生成的 ID 格式相同，若选到的号码已被占用会提示 "Not available"，换一个即可。

## 7. 验证清单

- 「设置 → 网络」里只有 API 地址被锁定（编译期 `OVERWRITE_SETTINGS`）；**登录前 ID 服务器、中继、Key 均为空**，且不会回落官方常量。
- 抓包确认没有 `rustdesk.com` / `admin.rustdesk.com` / `api.rustdesk.com` / `rs-ny.rustdesk.com` 的 DNS 或连接；登录前主机未与任何 hbbs 建连。
- 用账号登录后「设置 → 网络」的 ID 服务器、中继、Key 自动变为服务端下发值，Key 等于 `id_ed25519.pub`；服务端日志出现 `Private build active: api=..., hbbs/relay/key delivered on login` 与 `API will deliver rendezvous=..., relay=... on login`。
- 登录后地址簿出现该账号下所有登录过的机器；点击可免密直连（首次连接勾「记住密码」后回写 hash）。管理员账号的地址簿应出现组织内**全部**设备。
- `/admin` 后台能列出所有账号与设备；普通账号调用 `/api/admin/*` 返回 403；设备改归属后出现在目标账号地址簿中。
- 轮换测试：备份后替换 `id_ed25519`，或改 `RELAY` / `API_RENDEZVOUS_SERVER` / `API_RELAY_SERVER` 并重启服务端，重新登录（或触发 `/api/currentUser`）后三个选项自动更新，仍能连接，客户端无需重新打包。

## 8. 已知限制与可选彻底清理

1. **编译验证交给 GitHub Actions**：本机 `cargo check` 在 SMB 共享 + Rust 1.101 上 rustc 稳定崩溃（`0xc0000005`），Flutter/Dart 工具链也不可用。两个仓库均已新增 `.github/workflows/verify.yml`；服务端流水线会在 Linux 上执行 `cargo check`、测试、构建，并启动真实 hbbs/hbbr，通过自签名 HTTPS 验证健康检查、登录下发 key/rendezvous/relay、设备列表、会话恢复、注册渠道、管理后台的权限与设备分配、登出失效和登录限速。工作流已通过 actionlint，但需推送到 GitHub 后以实际运行结果为准。
2. **子模块常量仍在二进制里**：`RENDEZVOUS_SERVERS` / `RS_PUB_KEY` 未修改（两仓库 pin 的 `hbb_common` 版本不同，改子模块需要维护 fork）。私有构建下它们不可达；若要求源码级零残留，可在自己的 `hbb_common` fork 中把这两个常量改为组织地址/公钥，不影响本方案的收口逻辑。
3. **文案残留**：`src/lang/*.rs` 与 `src/ui/*.tis`（已废弃 Sciter UI）里仍有官方文档 URL 文案，Flutter 构建下不会展示，也未清理以免制造大 diff。
4. **更新入口 UI**：`desktop_home_page.dart` 的更新卡片依赖 `updateUrl` 非空，私有构建下 `check_software_update` 被禁后为空，因此不会显示；「关于」页的品牌文字会显示为 `kBrandName`，但标题 `translate('About RustDesk')` 未改（翻译键），如介意可一并替换。
5. **HTTPS 配置**：API 已支持 `API_TLS_CERT` / `API_TLS_KEY` 直接启用 TLS。客户端用 `private_build.py --api https://...` 指定；自签名证书仅用于测试，生产证书必须被客户端操作系统信任。未配置证书时仍会回落到明文 HTTP，并显示安全警告，因此仅限隔离测试。
6. **登录前的短暂窗口**：客户端启动到登录成功之间既没有 hbbs 地址也没有公钥，`rendezvous_mediator::start_all` 在私有构建下直接跳过连接（不会回落到官方服务器、也不会产生注册失败日志）；`CheckIfRestart` 保证登录写入三个选项后立即重连，无需重启客户端。
7. 工作区还有 45 个「仅权限位变化」的未提交文件（Linux→Windows/SMB 导致），与本次改造无关，提交时不要带进去；建议 `git config core.filemode false`。

## 9. 升级维护

改动集中在 3 个新文件 + 若干既有文件的小改动，合并上游版本时只需关注：

- `src/private_config.rs` 的 `apply()` 是否仍能拿到 `OVERWRITE_SETTINGS`，且只锁 `api-server`
- `src/rendezvous_mediator.rs::start_all` 中「私有构建且无 custom-rendezvous-server 则不启动连接」的守卫
- `src/common.rs` 的 `global_init` / `get_api_server_` / `check_software_update` / `get_key` 四个收口点
- `src/ipc.rs::CheckIfRestart` 的 `rendezvous_servers` / `key` / `relay_server` 监控是否被上游重构掉
- 服务端 `src/api.rs` 的 `server_settings()` / `ok_with_server()` 与 `ApiState` 三个下发字段；`main.rs` 传给 `api::start` 的公钥来源
- `flutter/lib/models/user_model.dart` 两处 `applyPrivateServerConfig` 调用，及 `hbbs.dart` 的 `LoginResponse` 三个字段
- `launchExternal*` 包装是否覆盖新增的 `launchUrl*` 调用（新增外链需人工补一次）

建议每次 rebase 后跑一遍 `grep -rn 'rustdesk\.com' flutter/lib src/common.rs src/private_config.rs` 核对残留。
