# Sweet Keyboard 設計メモ（ドラフト）

Linux / Fcitx5 向けのオンスクリーンキーボード（OSK）。
見た目と操作は Sweet IME の Android キーボード（`android/app/src/io/github/sweetime/KeyboardView.java`, `Theme.java`, `Icons.java`）を元にする。

- 第一のターゲットは **Sweet IME（fcitx5 アドオン `sweetime`）との併用**。
- Mozc など他のエンジンでも使えるようにする（エンジンに合わせて送り方を切り替える）。
- UI は **egui** で、軽く速く作る。
- **QWERTY（スマホ風配列）と US PC 配列を対象とする。** 12 キー（かなフリック）には対応しない（決定、2026-12-03）。

## 1. 構想

- OSK は「キーを押す板」と「候補・プリエディットの表示」だけを担当する。かな漢字変換は Fcitx5 上のエンジンに任せる。
- キー入力は Fcitx5 の仮想キーボード D-Bus API で Fcitx5 に渡す。Fcitx5 が今のエンジンに流す。
- 候補リストとプリエディットは Fcitx5 から D-Bus で受け取り、OSK 上部の候補バーに出す。候補をタップすると `SelectCandidate` を呼ぶ。

```
 [アプリ] ←(text-input / XIM / DBus frontend)→ [Fcitx5 + Sweet IME / Mozc]
                                                    ↑ ProcessKeyEvent / SelectCandidate
                                                    ↓ UpdateCandidateArea / UpdatePreeditArea / Show/Hide
                                              [sweet-keyboard (OSK, egui)]
```

## 2. Fcitx5 仮想キーボード API（fcitx5 本体 `src/ui/virtualkeyboard/virtualkeyboard.cpp` で確認済み）

Fcitx5 側の `virtualkeyboard` UI アドオン（`UIType=OnScreenKeyboard`, `OnDemand=True`）が窓口になる。

### OSK が公開するもの（Fcitx5 から呼ばれる）

- バス名: `org.fcitx.Fcitx5.VirtualKeyboard`。Fcitx5 はこの名前の owner を監視して、OSK が使えるかどうかを決める。
- オブジェクト: `/org/fcitx/virtualkeyboard/impanel`
- インターフェース: `org.fcitx.Fcitx5.VirtualKeyboard1`

| メソッド | 引数 | 用途 |
|---|---|---|
| `ShowVirtualKeyboard` | なし | OSK を表示 |
| `HideVirtualKeyboard` | なし | OSK を隠す |
| `UpdatePreeditArea` | `s` | プリエディット文字列（サーバー側 preedit のみ。下記注意） |
| `UpdatePreeditCaret` | `i` | プリエディット内のカーソル位置（UTF-8 文字数。-1 は無し） |
| `UpdateCandidateArea` | `as b b i i` | 候補一覧, hasPrev, hasNext, pageIndex, globalCursorIndex |
| `NotifyIMActivated` | `s` | IM の unique name（例 `sweetime`, `mozc`, `keyboard-us`） |
| `NotifyIMDeactivated` | `s` | 同上 |
| `NotifyIMListChanged` | なし | IM グループの変更 |

- Bulk 候補リスト（全候補が一括で来る場合）では hasPrev/hasNext=false, pageIndex=-1 になる。
- 候補が無いときは、空配列と (-1, -1) が来る。

### OSK が呼ぶもの（Fcitx5 側）

- バス名: `org.fcitx.Fcitx5.VirtualKeyboardBackend`
- オブジェクト: `/virtualkeyboard`
- インターフェース: `org.fcitx.Fcitx5.VirtualKeyboardBackend1`

| メソッド | 引数 | 用途 |
|---|---|---|
| `ProcessKeyEvent` | `u u u b u` | keyval(keysym), keycode, state, isRelease, time |
| `SelectCandidate` | `i` | 候補の選択（bulk のときは全体インデックス） |
| `PrevPage` / `NextPage` | なし | ページ送り（Pageable な候補リストのとき） |
| `ProcessVisibilityEvent` | `b` | 今の Fcitx5 側は何もしない |
| `SetVirtualKeyboardFunctionMode` | `u` | Full / Limited |

その他: `org.fcitx.Fcitx5` の `/virtualkeyboard` に `org.fcitx.Fcitx.VirtualKeyboard1`（`Show/Hide/ToggleVirtualKeyboard`）がある。トグル用のショートカットやトレイから使える。

### 挙動メモ

- `ProcessKeyEvent` は、フォーカス中の InputContext が無いと何もしない（Fcitx5 の TODO）。エンジンが消費しなかったキーは `forwardKey` でアプリへ送られる。
- Full モードでは、`KeyState::Virtual` 付きの通常キーイベントとしてエンジンに渡る。press と release の両方を送る。
- 物理キーボードのキー（Virtual なし）を受けると、Fcitx5 は PhysicalKeyboard モードに戻り、OSK は隠れる。
- 自動表示/非表示は Fcitx5 の `virtualKeyboardAutoShow` / `AutoHide` 設定に従う。
- **OnScreenKeyboard モードの間、Fcitx5 は PhysicalKeyboard 型の UI（classicui や Sweet UI の候補ウィンドウ）を使わない。** そのため、OSK の候補バーが唯一の候補表示になる。
- `UpdatePreeditArea` に来るのは `inputPanel.preedit()`（サーバー側）だけ。Sweet IME も Mozc も、クライアントが preedit に対応していれば `setClientPreedit` を使うので、通常は空になる。OSK は「変換中かどうか」を候補の有無やキーの履歴から判断する必要がある（Space/Enter のラベル切り替えに使う）。
- 自動表示は、DBus フロントエンド経由のクライアントが表示を求めたときだけ働く。Wayland の text-input のアプリでは、`sweet-keyboard --show` または `sweet-keyboard toggle`（`ShowVirtualKeyboard` / `ToggleVirtualKeyboard`）で OSK モードに入る。

### ショートカット（Ctrl / Alt / Super つきのキー）

- **Fcitx5 の Wayland フロントエンド（input-method-v2）は、エンジンが使わなかったキーを修飾キーなしでアプリへ転送する。** 転送は Fcitx5 自身の仮想キーボードで「キーの番号」だけを送り、修飾キーの状態は物理キーボードのものを写すだけだから。`ProcessKeyEvent` で Ctrl+A を送っても、text-input のアプリには「a」が届く（fcitx5 5.1.7 で確認。最新のソースでも同じ作り）。
- そこで OSK は、Ctrl・Alt・Super つきのキーと、Shift つきの文字以外のキー（Shift+Tab、Shift+矢印）を、**自分の仮想キーボード（`zwp_virtual_keyboard_v1`）で直接送る**（`crates/app/src/vkbd.rs`）。キーマップは US 配列で、`include` 指定の文字列をコンポジタの xkbcommon に組み立ててもらう。
  - sway では、このキーも Fcitx5 のキーボード横取り（grab）を通る。Fcitx5 は物理キーとして扱うので修飾キーごとアプリに届くが、PhysicalKeyboard モードに切り替わり、OSK に `HideVirtualKeyboard` を送ってくる。OSK は、直接送ってから 0.5 秒以内の Hide を無視し、`ShowVirtualKeyboard` を呼んで OSK モードに戻す。
  - 確認（2026-12-03、headless sway + fcitx5 5.1.7 + foot）: Ctrl+A、x、Tab、Shift+← が `^A x \t ESC[1;2D` として届いた（`E2E_SCENARIO=pc`）。
  - 確認（2026-12-03、Fedora 45 KDE Plasma / KWin 6.8.3 + fcitx5 5.1.23 + Konsole）:
    - layer-shell 表示（Plasma パネルのすぐ上に配置）、フォーカス非奪取、`sweet-keyboard toggle`、Sweet IME での日本語入力・変換候補選択（「かんじ」→「感じ」）、`config.toml`（Dracula テーマ・PC 配列起動）はすべて正常に動作。
    - KWin 6.8.3（`libkwin.so.6`）は `zwp_input_method_v1` のみを実装しており、**`zwp_virtual_keyboard_v1` 自体を一切実装していない**（特権 IM の `fcitx5-wayland-launcher` 経由でも存在しない）。そのため Fcitx5 アドオン側から `zwp_virtual_keyboard_v1` で送ることはできず、KDE Plasma 6 で修飾キー付きショートカットを送るには XDG Desktop Portal の `org.freedesktop.portal.RemoteDesktop` を使う必要がある。
    - そこで `zwp_virtual_keyboard_manager_v1` が無い環境では、まず **`/dev/uinput`**（`crates/app/src/uinput.rs`、`data/99-sweet-keyboard-uinput.rules` の udev ルールで一般ユーザーに権限付与）を使い、許可ダイアログ・トレイアイコンなしで送信する。`/dev/uinput` に書き込めない場合のみ、XDG Desktop Portal の `org.freedesktop.portal.RemoteDesktop`（`NotifyKeyboardKeycode`、`crates/app/src/portal.rs`）へフォールバックする（初回のみ許可ダイアログ、`restore_token` を `~/.local/state/sweet-keyboard/portal-token` に `0600` で保存）。
    - 実機確認済み: 初回承認後に `restore_token` が保存され、再起動後はダイアログなしで `Ctrl+A`（`^A`）・`Shift+←` が Konsole に届き、OSK も閉じずに維持された。
  - 未確認: Hyprland。
- 根本的には、wlroots 系（`zwp_input_method_v2`）は Fcitx5 側の転送処理、KDE Plasma（`zwp_input_method_v1`）は KWin / Fcitx5 側の `keysym` 修飾キー処理の改善が長期的な解決策になる。

## 3. エンジン別の入力方法

`NotifyIMActivated` の名前で入力方法を切り替える。既定は「汎用（ローマ字）」。

### Sweet IME（`sweetime`）

- Sweet IME の fcitx5 エンジンは `sweet_process_key(ctx, sym, unicode, mods, ...)` で keysym と Unicode の両方を見ている（`crates/fcitx5/cpp/engine.cpp`）。
  Android 版では、かなの文字コードをそのままエンジンに渡している。
- QWERTY（優先）: 英字・記号・BackSpace・Enter・Space・矢印は、通常の keysym で送る。Sweet IME のローマ字変換がそのまま使える。
  - Shift+英字は、`Shift` state 付きの keysym で送る（エンジンは `rawKey()` を見ているので Shift が残り、Android の `SHIFTED` と同じく英単語の入力が始まる）。
- 12 キー（後回し）: フリックのかなは **Unicode keysym（`0x01000000 | codepoint`）でそのまま送る**のを第一案にする。ローマ字に変換しないので、`n` の扱いや「っ」で迷わない。
  fcitx5 経由で、Sweet IME エンジンがかなの Unicode を受け付けるかは要検証。受け付けないなら、下の D-Bus にかなを直接渡すメソッドを足す。
- Android 版にある Native 側の特殊な操作（小゛゜, 半角スペース, Undo）は fcitx5 の keysym では表せない。そこで、**Sweet IME の fcitx5 アドオン側に専用の D-Bus を足す（決定）**。

#### Sweet IME 側に足す D-Bus（合意済み・sweet-ime 側で実装中）

決定事項と詳しい仕様は `docs/requests/sweet-ime-keyboard-dbus.md` にある。要点は次の通り。

- 戻り値は `b` だけ。`Undo` は SurroundingText に対応したクライアントだけで有効になる。
- OSK は、Shift を `Shift_L` の press/release として送らない。英字の state に Shift ビットを立てて送る。
- Shift+Space は Sweet IME の既定の割り当てで HalfSpace になる。OSK はキー割り当てに依存しないように `HalfSpace` メソッドを呼ぶ。

Sweet IME の fcitx5 アドオンは fcitx5 のプロセス内で動いている。そこで、fcitx5 の `dbus` アドオンの接続（バス名 `org.fcitx.Fcitx5`）にオブジェクトを追加する。
対象は、Fcitx5 の `mostRecentInputContext()`（`VirtualKeyboardBackend` と同じ決め方）。その IC の IM が `sweetime` でないときは、何もしないかエラーを返す。

- オブジェクト: `/sweetime/keyboard`
- インターフェース: `io.github.sweetime.Keyboard1`

| 種類 | 名前 | 引数 | 用途 |
|---|---|---|---|
| メソッド | `KanaVariant` | なし | 直前のかなを 小→゛→゜ で切り替える（Android の `KEY_KANA_VARIANT`） |
| メソッド | `HalfSpace` | なし | 日本語入力中に半角スペースを入れる（Android の `KEY_HALF_SPACE`） |
| メソッド | `Undo` | なし | 直前の確定を取り消す（Android の Undo キー） |
| メソッド | `GetState` | → `(bbb)` | composing, converting, canUndo |
| シグナル | `StateChanged` | `b b b` | composing, converting, canUndo が変わったとき |
| 予備 | `InsertKana` | `s` | Unicode keysym が通らなかった場合の 12 キー用 |

- `StateChanged` を使うと、「変換中かどうかを OSK が知れない」問題（`UpdatePreeditArea` が空になる件）も Sweet IME では解決する。Space の「変換/次候補」と Enter の「確定」のラベルに使う。
- バージョンは、インターフェース名の末尾の数字で管理する。OSK は、このオブジェクトが無い場合（古い Sweet IME）でも、通常のキー入力だけで動くようにする。
- 実装は sweet-ime リポジトリ（`crates/fcitx5/cpp/engine.cpp` と Rust 側の C ABI）への別 PR になる。
- Sweet IME の候補は `CommonCandidateList`（1 ページぶんだけ、ページングはエンジン側）。OSK の候補バーは「今のページ」を出す。次のページへは Space / Page_Down キーを送って進める。
- Sweet IME と同じテーマ名・配色を使う（`crates/engine/src/theme.rs` と Android の `Theme.java`）。既定（`theme = "sync"`）では `~/.config/sweet-ime/config.txt`（および `theme = custom` のときは `user_theme.txt`）を読み込んで自動同期し、OSK の表示時・`sweetime` 切替時に更新を反映する（`crates/app/src/sweet_sync.rs`）。システム設定のライト/ダークは `org.freedesktop.portal.Settings`（`color-scheme`）から取得する。

### Mozc（`mozc`）ほか汎用

- QWERTY: そのまま keysym を送る（`a`, `Shift`+`A`, `BackSpace`, `Return`, `space`, `Left`, `Right` …）。
- かなフリック: かなを**ローマ字列に変換して keysym 列で送る**（あ→`a`, か→`k a`, ん→`n n`, ぁ→`x a`, ー→`minus`, 、→`comma`, 。→`period`）。
- 小゛゜キー: 直前に打ったかなを OSK 側で覚えておき、`BackSpace` + 変化後のかなのローマ字を送る（例: か → が）。
- 記号: 対応する keysym があれば keysym、無い文字は Unicode keysym で送る。受け付けないエンジンへのフォールバックは要検証。
- keycode は 0 で送る。QWERTY のローマ字入力では、fcitx5-mozc でも問題なかった（下の確認結果）。かな入力モードなど keycode を見る設定は未確認。

#### fcitx5-mozc で確認したこと（2026-12-03、WSL の Ubuntu 24.04、fcitx5 5.1.7、fcitx5-mozc 2.28）

`E2E_IM=mozc tests/e2e/run-sway.sh` で、かんじ → Space ×2 → 次のページ → 前のページ → 1 つ目の候補 → Enter と入力し、foot に「感じ」が届いた。

- 地球儀キーは `Zenkaku_Hankaku` を送り、fcitx5 が `keyboard-us` ⇔ `mozc` を切り替える。
- **Mozc は root で動かない。** `mozc_server` は root で起動すると何も出さずに終わる。そのため fcitx5-mozc は、サーバーを待つ間 fcitx5 全体を 80 秒ほど止めてしまう。テストは一般ユーザー（WSL では `osktest`）で行う。
- 候補は `textWithComment` の形で来る（例: `カンジ [[全] カタカナ]`）。OSK は末尾の ` [...]` を注釈とみなし、小さく薄い色で出す。
- 候補は 1 ページ 9 件で、`has_prev` / `has_next` が来る。OSK は候補バーの右端（隠すボタンの左）に ◀ ▶ を出し、`PrevPage` / `NextPage` を呼ぶ。
- クライアントが preedit を表示するので、`UpdatePreeditArea` はいつも空になる。そこで OSK は、送ったキーと候補の有無から「変換中かどうか」を推測する（`crates/fcitx/src/guess.rs`）。1 回目の Space で Mozc は候補一覧を閉じるが、推測では変換中のままになるので、Space は「次候補」、Enter は「確定」と表示される。
  - 推測の限界: BackSpace で読みを全部消しても、それはわからない。次に確定するか IM が切り替わるまで「変換」「確定」の表示が残る（キーの動きには影響しない）。
- ページを送ったあと、候補バーのカーソルは新しいページの先頭を指す。一方、アプリ側の変換中の文字は Mozc の選択（前のページの候補）のままになる。これは fcitx5 と Mozc の挙動。

## 4. 画面・ウィンドウ

- 画面の要素
  - ページ: QWERTY / 記号 / 記号2 / テンキー を先に作る。かなフリック（4x4 + 機能キー）は後回し。レイアウトと寸法（行高 53/58/64dp、キー間 2.5/3dp、Enter と ?123 はピル型）は `KeyboardView.build()` / `layoutKeys()` をそのまま移植する。
  - 上部に候補バー（候補とページ送り。候補が無いときはツールバー）。
  - テーマは Sweet ライト/ダーク, さくら, 抹茶, ミッドナイト, ラベンダー, Dracula（Material 3 は Linux では baseline の固定色）。
  - フリックガイド、キープレビュー、長押しヒント、キーリピート（BackSpace/矢印）、スペースバーのスワイプによるカーソル移動も移植する。
- フォーカスを奪わないことが必須。
  - Wayland: `wlr-layer-shell` で画面下に貼り付け、`keyboard_interactivity = none` にして exclusive zone を確保する。KDE Plasma / wlroots 系 / Hyprland で動く。
  - **GNOME は後回し（決定、2026-12-03）。** Mutter は layer-shell に対応していない。対応するときは、GNOME Shell 拡張機能を「器」にする案が有力。拡張機能が `Main.layoutManager.addTopChrome(..., { affectsStruts: true })` で画面下に表示領域を置き、入力を D-Bus で Rust 側に渡して、Rust 側が描いた画像を表示する。先に試作で確かめること: GNOME（Mutter → IBus 経路の fcitx5）で仮想キーボード API のキーが届くか、拡張機能の表示がフォーカスを奪わないか。
  - **X11 には対応しない（決定、2026-12-03）。** Wayland（layer-shell のあるコンポジタ）だけを対象にする。
- 入力はタッチを優先し、マウスでも使えるようにする。マルチタッチのロールオーバーは Android 版の `onTouchEvent` に合わせる。

## 5. 技術スタック（Rust + egui）

### 方針: 軽量・高速

- egui は即時モードなので、**入力イベントか D-Bus 通知が来たときだけ再描画する**（`request_repaint` 駆動、アイドル時の CPU 0%）。アニメーション中（フリックガイドなど）だけ連続描画する。
- キーを押した瞬間に、まず D-Bus の `ProcessKeyEvent` を非同期で送り、その後で描画する。描画を待ってから送らない。
- キーボードは egui のウィジェットを並べるのではなく、`Painter` で自前描画する（Android の Canvas 描画をほぼそのまま移植）。ヒットテストも自前でやる。egui のレイアウト計算を毎フレーム走らせない。
- フォントは日本語フォント 1 本を起動時にロードする（Noto Sans CJK JP などを fontconfig で探す）。グリフは egui のアトラスにキャッシュされる。

### ウィンドウの統合

eframe（winit）は layer-shell に対応していないので、**Wayland は自前で統合する**。

**描画は GPU を使わず CPU で行う（決定、2026-12-03）。** egui が出した三角形メッシュを、自前のソフトウェアレンダラ（`crates/view/src/soft.rs`）で 32bit ARGB のバッファに描き、`wl_shm` で渡す。

- 理由: EGL/GL のコンテキストが要らないので、依存もメモリも軽くなる。WSLg や GPU の無い環境でも同じように動く。キーボードは入力があったときだけ描き直し、図形もほぼ角丸の矩形と文字なので、CPU で十分に間に合う。
- 計測: Windows の release ビルドで、824x568 px（2 倍スケール）の 1 フレームが約 9.5 ms（egui の処理とメッシュ化を含む）。`SoftRenderer` は前フレームの shape 差分から変更領域（dirty rect）だけを再描画し、Wayland の `damage_buffer` にもその範囲だけを渡す（変化が無ければ描画・コミット自体を省略）。

| 役割 | crate |
|---|---|
| UI 描画 | `egui` 0.37（Sweet IME 設定アプリと同じバージョン）。Painter で描き、自前のソフトウェアレンダラで画素にする |
| Wayland + layer-shell | `smithay-client-toolkit` 0.20（`wlr-layer-shell`, seat/touch/pointer, `wl_shm`, calloop） |
| D-Bus | `zbus` 5（pure Rust。サービス公開と呼び出しの両方） |
| 設定 | `serde` + `toml`（`~/.config/sweet-keyboard/config.toml`、`data/config.example.toml`）。CLI 引数で上書き可能 |

- Wayland 側の統合は、SCTK のポインタ/タッチのイベントを `Osk` に直接渡す。egui の `RawInput` は経由しない。
- 画面スケールは、`wp_fractional_scale_manager_v1` と `wp_viewporter` による小数スケールに対応（非対応のコンポジタでは整数 `wl_surface` スケールにフォールバック）。

### クレート構成（workspace）

- `crates/layout` … ページ・キー定義、寸法、ヒットテスト、タッチ処理（長押し、リピート、スワイプ、ロールオーバー、Shift）、送信する keysym。UI 非依存なので、Windows でもユニットテストできる。
- `crates/view` … egui `Painter` によるキーボード・候補バーの描画、テーマ、アイコン、フォント探し、ソフトウェアレンダラ。
- `crates/fcitx` … zbus で上記 D-Bus API。呼び出しは専用スレッドで順番に実行する。Sweet IME が無いときの代わりの送り方もここにある（`commands.rs`、バス無しでテストできる）。
- `crates/app` … Linux の本体（バイナリ `sweet-keyboard`）。今は Wayland（SCTK + layer-shell + `wl_shm`）だけ。
- `crates/preview` … どの OS でも見た目を確かめるための eframe アプリ。`--soft` でソフトウェアレンダラの結果を PNG に出せる。

## 6. 開発環境

- 手元は Windows 11（Rust 1.100 / cargo あり）。`layout` はここでテストできる。`view` は eframe の通常ウィンドウでプレビューするデバッグ用バイナリを用意して、Windows でも見た目を確認できるようにする。
- Linux の確認は WSL ディストロ `SweetImeCheck-00ecf3b6e7`（Ubuntu 24.04）で行う。WSLg の Weston は layer-shell に対応していないので、headless の sway（pixman 描画）の中で動かす（`tests/e2e/run-sway.sh`）。Rust、sway、foot、grim、Noto CJK、fcitx5-mozc、一般ユーザー `osktest` を入れてある。
- Fcitx5 の確認は、Sweet IME の `crates/fcitx5/tests/run-dbus-harness.sh` と同じように、プライベート D-Bus 上で fcitx5 + sweetime / fcitx5-mozc を起動して行う。
- 利用者側の前提: fcitx5 5.1 以降（virtualkeyboard アドオン入り）、Sweet IME の fcitx5 アドオン、または fcitx5-mozc。

## 7. 未決事項 / 要検証

1. （12 キーを作るとき）fcitx5 経由で、Sweet IME エンジンがかなの Unicode keysym を受け付けるか。
2. ~~Sweet IME 専用機能の渡し方~~ → Sweet IME 側に D-Bus（`io.github.sweetime.Keyboard1`）を足す。細部も合意済み（要望書の「0. 決定事項」）。
3. fcitx5-mozc が `KeyState::Virtual` 付き・keycode 0 のキーを正しく処理するか。
4. 変換中かどうかを OSK がどう知るか。Sweet IME は `StateChanged` で解決する。Mozc は候補の有無とキーの履歴から推測する。
5. フォーカスのある IC が無いとき（`ProcessKeyEvent` が捨てられる）の扱い。Wayland なら `zwp_virtual_keyboard_v1` で直接送る案がある。
6. ~~X11 でフォーカスを奪わないウィンドウにできるか~~ → X11 には対応しない。
7. Sweet IME とテーマ・設定をどこまで共有するか（Sweet IME のリポジトリを git 依存にして `sweet-engine` の theme を使う / 値だけコピーする）。

## 8. 進め方（案）

1. `layout`: QWERTY・記号・テンキーのページ定義、寸法、ヒットテスト、送信する keysym 列を、テスト付きで移植する。
2. `view`: egui Painter で描画する。eframe のプレビュー用バイナリで見た目を確認する（Windows で可）。
3. `fcitx`: Fcitx5 仮想キーボード API の D-Bus サービスとバックエンド呼び出しを作り、モックでテストする。
4. `app`: Wayland（SCTK + layer-shell + egui_glow）版を先に作り、WSL / 実機で Sweet IME と結合確認する。その後 Mozc でも確認する。
5. sweet-ime 側: `io.github.sweetime.Keyboard1` を実装する（別 PR）。OSK 側で `StateChanged`・`HalfSpace`・`Undo` に対応する。
6. 設定ファイル、パッケージング（Nix / .desktop / autostart）を作る。Sweet IME の `flake.nix` に入れることも検討する。
7. 12 キー（かなフリック）と `KanaVariant`。
