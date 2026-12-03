# Sweet Keyboard

Linux（Wayland）+ Fcitx5 向けの軽量なオンスクリーンキーボード（OSK）です。
[Sweet IME](https://github.com/frost-1256/sweet-ime)（`sweetime`）との連携を第一目標にしつつ、`fcitx5-mozc` などの一般的な Fcitx5 エンジンでも動作します。

- **フォーカスを奪わない Wayland ネイティブ実装**（`wlr-layer-shell` + `wl_shm` CPU 描画）
- **スマホ風 QWERTY 配列** と **US PC 配列**（Esc / Tab / Ctrl / Alt / Super / Fn / 矢印）をツールバーからワンタップ切り替え
- **Sweet IME 専用 D-Bus 連携**（`io.github.sweetime.Keyboard1` による変換状態・モード同期、半角スペース、Undo）
- **Mozc 対応**（候補の注釈表示、ページ送り ◀ ▶、変換状態の推測）
- **9 種類のテーマ** と `~/.config/sweet-keyboard/config.toml` による設定

## 対応環境

- **必須**: `wlr-layer-shell` に対応した Wayland コンポジタ（KDE Plasma、sway、Hyprland など）
- **必須**: Fcitx5 5.1 以降（`virtualkeyboard` アドオンおよび `dbus` アドオン入り）
- **推奨**: 日本語フォント（Noto Sans CJK など。無い場合は `config.toml` の `font` または `--font` で指定）
- **非対応**:
  - X11（対応予定なし）
  - GNOME（Mutter が `wlr-layer-shell` 非対応のため現時点では対象外）

> **動作確認済み環境**:
> - **Fedora 45 / KDE Plasma (KWin 6.8.3) + Fcitx5 5.1.23 + Sweet IME**: layer-shell 表示、フォーカス非奪取、`toggle`、日本語入力・候補選択、PC 配列、`config.toml`、および XDG Desktop Portal `RemoteDesktop` 経由のショートカット送信（`Ctrl+A` / `Shift+←` など）を確認済み。
> - **headless sway + Fcitx5 5.1.7（Sweet IME / fcitx5-mozc 2.28）**: 日本語入力・候補選択・ページ送り・`zwp_virtual_keyboard_v1` 経由のショートカット送信すべて確認済み。
> - Hyprland は未確認です。

## インストール

### リリースアーカイブ（推奨・アプリ内アップデート対応）

[GitHub Releases](https://github.com/frost-1256/sweet-keyboard/releases/latest) から `SweetKeyboard-Linux-<arch>.tar.gz`（`x86_64` または `aarch64`）をダウンロードし、同梱の `install.sh` を実行します。

```sh
tar -xzf SweetKeyboard-Linux-x86_64.tar.gz
cd sweet-keyboard-linux-x86_64
./install.sh              # ユーザー導入（~/.local）
# またはシステム全体へ導入（udev ルールも自動配置）:
# sudo ./install.sh
```

アンインストールは `./install.sh --uninstall`（または `sudo ./install.sh --uninstall`）を実行してください。`install.sh` で導入した場合は、設定アプリ（`sweet-keyboard-settings`）の「情報」ページからワンクリックで最新バージョンへ更新できます。

### Nix Flake

```sh
nix run github:frost-1256/sweet-keyboard
# またはプロファイルへ導入
nix profile install github:frost-1256/sweet-keyboard
```

`overlays.default` および開発用 `devShells.default` も提供しています。

### ソースからビルド

Rust ツールチェイン（edition 2024 対応）が必要です。

```sh
cargo build --release -p sweet-keyboard -p sweet-keyboard-settings
install -Dm755 target/release/sweet-keyboard ~/.local/bin/sweet-keyboard
install -Dm755 target/release/sweet-keyboard-settings ~/.local/bin/sweet-keyboard-settings
```

`~/.local/bin` に `PATH` が通っていることを確認してください。設定画面は `sweet-keyboard-settings`（または `data/sweet-keyboard-settings.desktop` を `~/.local/share/applications/` に配置）から起動できます。変更は自動保存され、次にキーボードを表示したとき再起動なしで反映されます。

## 使い方

### 1. バックグラウンドで起動する

```sh
sweet-keyboard
```

起動するとセッション D-Bus 上に `org.fcitx.Fcitx5.VirtualKeyboard` を登録し、Fcitx5 からの表示指示を待ち受けます。起動直後に表示したい場合は `--show` を付けてください。

```sh
sweet-keyboard --show
```

### 2. 表示 / 非表示を切り替える

別の端末やショートカット、パネルボタンなどから次を実行すると、Fcitx5 経由でキーボードの表示・非表示を切り替えられます。

```sh
sweet-keyboard toggle
```

> **Fcitx5 での自動表示について**
> Fcitx5 の `DBus Virtual Keyboard`（`virtualkeyboard`）アドオンは `OnDemand` のため、`sweet-keyboard` が起動していれば自動で連携されます。ただし Wayland の `text-input` アプリではフォーカス移動だけでは自動表示されない場合があるため、コンポジタのショートカットやパネルボタンに `sweet-keyboard toggle` を割り当てておくのがおすすめです。物理キーボードを押すと Fcitx5 は自動的に物理キーボードモードへ戻り、OSK は隠れます。

### 3. 自動起動の設定

環境に合わせて以下のいずれかを利用できます。

#### XDG Autostart（KDE Plasma など）

```sh
install -Dm644 data/sweet-keyboard.desktop ~/.config/autostart/sweet-keyboard.desktop
```

`~/.local/bin` がログイン時の `PATH` に含まれない環境では、`Exec=` 行をフルパス（例: `/home/<user>/.local/bin/sweet-keyboard`）に書き換えてください。

#### systemd ユーザーサービス

```sh
install -Dm644 data/sweet-keyboard.service ~/.config/systemd/user/sweet-keyboard.service
systemctl --user daemon-reload
systemctl --user enable --now sweet-keyboard.service
```

バイナリを `/usr/local/bin/sweet-keyboard` など別の場所に置いた場合は、サービスファイル内の `ExecStart=` を合わせて変更してください。

#### sway / Hyprland の設定に直接書く例

```text
# sway (~/.config/sway/config)
exec sweet-keyboard
bindsym $mod+k exec sweet-keyboard toggle
```

```text
# Hyprland (~/.config/hypr/hyprland.conf)
exec-once = sweet-keyboard
bind = $mainMod, K, exec, sweet-keyboard toggle
```

## 設定ファイル（`config.toml`）

設定ファイルは `~/.config/sweet-keyboard/config.toml`（`$XDG_CONFIG_HOME` 設定時は `$XDG_CONFIG_HOME/sweet-keyboard/config.toml`）から自動で読み込まれます。

サンプルをコピーして編集してください。

```sh
install -Dm644 data/config.example.toml ~/.config/sweet-keyboard/config.toml
```

### 設定項目

| キー | 型 | 既定値 | 説明 |
|---|---|---|---|
| `theme` | 文字列 または 整数 | `"sync"` | テーマ名（`"sync"` で Sweet IME の設定に自動同期）または番号（`0`〜`8`）。一覧は下記参照 |
| `layout` | `"phone"` \| `"pc"` | `"phone"` | 起動時の配列（スマホ風 QWERTY / US PC 配列） |
| `row_height` | 数値 (dp) | `58.0` | 行の高さ（`24.0`〜`120.0`。PC 配列は約 0.85 倍） |
| `number_row` | 真偽値 | `false` | スマホ配列で数字段を常時表示する（`false` なら上段長押し） |
| `punctuation_width` | 数値 | `1.0` | スマホ配列の句読点キー幅倍率（`0.5`〜`2.0`） |
| `font` | パス文字列 | 自動検索 | 日本語フォントファイルのパス（先頭の `~/` 展開に対応） |
| `update_check` | 真偽値 | `true` | 設定アプリ起動時に GitHub Releases でアップデートを自動確認する |
| `update_channel` | `"stable"` \| `"beta"` \| `"alpha"` | `"stable"` | アップデート確認の対象チャンネル |

### テーマ一覧

| 番号 | 設定名（`theme`） | 日本語名 / 説明 |
|---|---|---|
| — | `sync`（既定） | Sweet IME（`~/.config/sweet-ime/config.txt` / `user_theme.txt`）に自動同期 |
| `0` | `auto` | Sweet（システムのライト/ダークに追従） |
| `1` | `sweet-light` | Sweet ライト |
| `2` | `sweet-dark` | Sweet ダーク |
| `3` | `material` | Material 3 |
| `4` | `sakura` | さくら |
| `5` | `matcha` | 抹茶 |
| `6` | `midnight` | ミッドナイト |
| `7` | `lavender` | ラベンダー |
| `8` | `dracula` | Dracula |

### コマンドラインオプション

CLI 引数は `config.toml` の設定を上書きします。

```text
sweet-keyboard [--show] [--config PATH] [--theme NAME|N]
               [--layout phone|pc] [--pc] [--font PATH]
sweet-keyboard toggle
```

- `--show`: 起動時にキーボードを表示する
- `--config PATH`: 読み込む設定ファイルのパスを明示指定する
- `--theme NAME|N`: テーマ名または番号を指定する（例: `--theme dracula`、`--theme 2`）
- `--layout phone|pc`: 初期配列を指定する
- `--pc`: `--layout pc` の短縮指定
- `--font PATH`: 使用するフォントファイルを指定する

デバッグログを出したい場合は環境変数 `SWEET_KEYBOARD_DEBUG=1` を付けて起動します。

## 配列と操作

- **スマホ配列 / PC 配列の切り替え**: 候補バーの左端にあるキーボードアイコンをタップします（PC 配列中はアクセント色で点灯）。
- **PC 配列の修飾キー（Ctrl / Alt / Super / Fn）**:
  - 1 回タップで次の 1 キーに適用
  - 2 回連続タップでロック（ラベル下にライン表示）、もう一度タップで解除
- **PC 配列の Fn 組み合わせ**:
  - `Fn + 1..0, -, =` → `F1`〜`F12`
  - `Fn + Esc` → `` ` ``（Shift 併用で `~`）
  - `Fn + ⌫` → `Delete`（長押しリピート対応）
  - `Fn + ← / → / ↑ / ↓` → `Home` / `End` / `PgUp` / `PgDn`
- **ショートカットの送信**: Fcitx5 の Wayland フロントエンドが転送キーの修飾状態を落とす制約を避けるため、Ctrl / Alt / Super 付きキーおよび Shift+矢印 / Shift+Tab は次の優先順で直接送信します。
  1. **`zwp_virtual_keyboard_v1`**（sway / Hyprland などの wlroots 系）
  2. **`/dev/uinput`**（KDE Plasma など `zwp_virtual_keyboard_v1` が無い環境向け。許可ダイアログ・トレイアイコンなし）
  3. **XDG Desktop Portal `RemoteDesktop`**（`/dev/uinput` の権限が無い場合のフォールバック。初回のみ許可ダイアログが表示され、トークンを `~/.local/state/sweet-keyboard/portal-token` に保存）

KDE Plasma などで許可ダイアログやトレイアイコンを一切出さずにショートカットを使いたい場合は、同梱の udev ルールをインストールしてください。

```sh
sudo install -Dm644 data/99-sweet-keyboard-uinput.rules /etc/udev/rules.d/99-sweet-keyboard-uinput.rules
sudo udevadm control --reload-rules
sudo udevadm trigger /dev/uinput
```

## 開発・テスト

```sh
# ユニットテスト（Windows / Linux 共通）
cargo test --workspace

# プレビューアプリで見た目を確認（Windows / Linux / macOS）
cargo run -p sweet-keyboard-preview -- --theme dracula --pc

# headless sway による結合テスト（Linux / WSL）
cargo build --release -p sweet-keyboard --bin sweet-keyboard --example vtap
E2E_IM=mozc tests/e2e/run-sway.sh /tmp/osk-e2e-mozc
```

詳しい設計は [docs/design.md](docs/design.md) を参照してください。

## ライセンス

MIT
