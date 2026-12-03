# 要望書: Sweet IME fcitx5 アドオンに OSK 向け D-Bus インターフェースを追加する

- 依頼元: sweet-keyboard（Linux / Fcitx5 向けオンスクリーンキーボード、Rust + egui）
- 依頼先: sweet-ime リポジトリ `crates/fcitx5`（C++ フロントエンド `cpp/engine.cpp` と Rust C ABI `src/ffi.rs`, `src/lib.rs`）
- 日付: 2026-12-03
- 状態: sweet-ime 側で実装済み（`develop` のコミット `a192cdd`、未 push。2026-12-03）

## 実装結果のメモ（sweet-ime 側からの報告）

- `GetState` の戻り値は構造体 `(bbb)` ではなく、**出力引数 3 つ（`b b b`）**。並びは `StateChanged` と同じ（composing, converting, canUndo）。
- Sweet IME のアドオンは OnDemand なので、sweetime が一度有効になるまで `/sweetime/keyboard` は存在しない。OSK は `NotifyIMActivated("sweetime")` のあとで調べる。
- フォーカスが無い、または IM が sweetime でないときは、どのメソッドも false を返す。`GetState` は (false, false, false) を返す。
- `StateChanged` は、`updateUI` のあとに値が変わったときに送られる。activate と reset では必ず送られ、deactivate では (false, false, false) が送られる。
- `HalfSpace` は、直接入力のときも自分で半角スペースをコミットして true を返す。
- `Undo` は、SurroundingText に対応していて、カーソルの直前に確定テキストがあり、選択が無いときだけ動く。パスワード欄やプライベートな欄では false になる。
- 確認済み: WSL の Ubuntu 24.04、fcitx5 5.1.7、私的な dbus-run-session 上のハーネス（ALL PASSED）と `cargo test`。
- 未確認: dbus アドオンを無効にした状態での実行。実際の GTK / Qt アプリでの `Undo`。

## 追加分: モードの取得と設定（`develop` のコミット `507cce0`、未 push）

| 種類 | 名前 | シグネチャ | 内容 |
|---|---|---|---|
| メソッド | `GetMode` | `() → b` | 日本語モード（`sweet_is_open`）なら true |
| メソッド | `SetMode` | `(b japanese) → b` | メニューのローマ字・直接入力と同じ切り替え。今と同じモードを指定しても true。直接入力にすると入力中の文字は確定する |
| シグナル | `ModeChanged` | `(b japanese)` | 物理キー、メニュー、`SetMode` のどれでモードが変わっても送られる。activate と reset では必ず送られ、deactivate では false が送られる |

- **注意:** fcitx5 の既定では `Zenkaku_Hankaku` が fcitx5 本体の切り替えキー（Trigger Input Method）になっている。そのため `Zenkaku_Hankaku` を送ると、Sweet IME のモードではなく IM そのもの（`keyboard-us` ⇔ `sweetime`）が切り替わる。OSK の地球儀キーは、Sweet IME では `SetMode` を使う。`Zenkaku_Hankaku` は、`SetMode` の無い古い Sweet IME と他のエンジン（Mozc など）のときの代わりに使う。この場合は IM の切り替えになる。

## 0. 決定事項（sweet-ime 側との合意）

- 名前は案のまま（バス `org.fcitx.Fcitx5`、パス `/sweetime/keyboard`、インターフェース `io.github.sweetime.Keyboard1`）。
- メソッドの戻り値は `b` だけ。状態は `GetState` / `StateChanged` で伝える。
- `Undo` は、SurroundingText に対応したクライアントでだけ有効にする。カーソルの直前に確定テキストが残っているか確かめてから消し、読みに戻す。対応していないクライアントでは `canUndo` を false にする。Linux 版の確定取り消しは、これが初めての対応になる。
- Shift+Space は、既定のキー割り当てですでに HalfSpace になる。`HalfSpace` メソッドは、キー割り当てに依存しない経路として用意する。
- Shift 単独のタップは、既定では何にも割り当てられていない（ユーザーが割り当てることはできる）。OSK は英字の state に Shift ビットを立てて送る方針で問題ない。

## 1. 背景

sweet-keyboard は、Fcitx5 の仮想キーボード API（`virtualkeyboard` UI アドオン、`org.fcitx.Fcitx5.VirtualKeyboardBackend1.ProcessKeyEvent`）でキーを Fcitx5 に渡す OSK。
渡したキーは、Fcitx5 から今のエンジン（Sweet IME）に `KeyState::Virtual` 付きの通常のキーイベントとして届く。
見た目と操作は、Sweet IME の Android キーボード（`android/app/src/io/github/sweetime/KeyboardView.java`）を移植する。

通常のキー（英字、記号、BackSpace、Enter、Space、矢印、Shift 付きの英字）は keysym で送れば足りる。
ただし、Android 版にある次の操作は X の keysym では表せない。

| Android 版 | エンジン側 | 用途 |
|---|---|---|
| `Native.KEY_KANA_VARIANT` (-8) | `Key::KanaVariant` | 小゛゜キー: 直前のかなを 小→濁点→半濁点 で切り替える |
| `Native.KEY_HALF_SPACE` (-9) | `Key::HalfSpace` | 日本語入力中の Shift+Space: 半角スペース |
| `Native.undoCommit(ctx, text)` | `Key::UndoCommit` / `session.undoable_commit()` | 直前の確定を取り消して読みに戻す（Undo キー） |
| `KeyboardView.setState(composing, converting, ...)` | `Native.converting(ctx)` など | Space（変換/次候補）と Enter（確定）のラベル切り替え |

最後の項目について: Sweet IME は、クライアントが preedit に対応していれば `setClientPreedit` を使う。
そのため Fcitx5 の `virtualkeyboard` アドオンから OSK に届く `UpdatePreeditArea` は空になり、OSK は「変換中かどうか」を知ることができない。

そこで、Sweet IME の fcitx5 アドオンに、OSK 専用の小さな D-Bus インターフェースを追加してほしい。

## 2. インターフェース案

Sweet IME のアドオンは fcitx5 のプロセス内で動く。そこで、fcitx5 の `dbus` アドオンのバス接続（バス名 `org.fcitx.Fcitx5`）にオブジェクトを追加する。新しいバス名は取らない。

- バス名: `org.fcitx.Fcitx5`（既存。fcitx5 の dbus アドオンの接続）
- オブジェクトパス: `/sweetime/keyboard`
- インターフェース: `io.github.sweetime.Keyboard1`

| 種類 | 名前 | シグネチャ | 内容 |
|---|---|---|---|
| メソッド | `KanaVariant` | `() → b` | `Key::KanaVariant` を処理する。消費したら true |
| メソッド | `HalfSpace` | `() → b` | `Key::HalfSpace` を処理する。エンジンが消費しなければ半角スペースをコミットする。true/false は処理したかどうか |
| メソッド | `Undo` | `() → b` | 直前の確定を取り消して読みに戻す。できなかったら false |
| メソッド | `GetState` | `() → (bbb)` | composing, converting, canUndo |
| シグナル | `StateChanged` | `(b composing, b converting, b canUndo)` | 3 つのどれかが変わったときに送る |
| 予備（後で） | `InsertKana` | `(s) → b` | 12 キー用。Unicode keysym（`0x01000000 \| cp`）でかなが通らなかった場合だけ追加する |

### 対象とする InputContext

- `instance->mostRecentInputContext()` を対象にする（fcitx5 の `VirtualKeyboardBackend::processKeyEvent` と同じ決め方）。
- その IC が無い、フォーカスが無い、または今の IM が `sweetime` でない場合は、何もせずに false を返す（エラーにはしない）。

### 状態の意味

- `composing`: 未確定の読みがある（preedit が空でない）。
- `converting`: 変換中（候補を選んでいる段階。Android 版で Space が「次候補」になる状態）。
- `canUndo`: `Undo` が成功しうる（Android 版で Undo キーが有効な状態。`session.undoable_commit()` がある、かつ private field でない）。

### StateChanged を送るタイミング

- `updateUI(ic, ctx)` の後に、前回送った値と比べて変わっていたら送る。
- IC のフォーカスが移ったとき（focusIn / activate / deactivate / reset）も、その IC の値で送り直す。

## 3. 実装のメモ（sweet-ime 側）

- `KanaVariant` / `HalfSpace` は、エンジンにはもう `Key::KanaVariant` / `Key::HalfSpace` がある（`crates/android/src/lib.rs` の `key_of`）。
  fcitx5 用の Rust 側（`crates/fcitx5/src/lib.rs`）からこれらを流す C ABI（例: `sweet_process_special(ctx, kind) -> u32`、戻り値は `sweet_process_key` と同じ `SWEET_RESULT_*`）を足す。C++ 側は結果を見て `updateUI` / `modeChanged` を呼ぶ。
- `Undo` について。Android 版は、エディタ上で直前の確定テキストが本当に残っているかを `commitEnd(ic, target.text)` で確かめてから `undoCommit` している。
  - fcitx5 では、`CapabilityFlag::SurroundingText` があれば `ic->surroundingText()` で確かめて、`ic->deleteSurroundingText(-len, len)` で確定テキストを消してから、読みに戻す。
  - SurroundingText が無いクライアントでは確かめられないので、`canUndo` を false にする（安全側）。
- `converting` / `composing` を取る C ABI が無ければ足す（例: `sweet_state(ctx) -> u32` のビットフラグ）。
- アドオンの依存に `dbus` を足す（`sweetime-addon.conf.in` の `[Addon/OptionalDependencies]`）。dbus アドオンが無い環境でも、Sweet IME 本体は今まで通り動くようにする。
- オブジェクトは `dbus()->call<IDBusModule::bus>()` のバスに `addObjectVTable("/sweetime/keyboard", "io.github.sweetime.Keyboard1", ...)` で登録する（fcitx5 本体の `src/ui/virtualkeyboard/virtualkeyboard.cpp` の `VirtualKeyboardService` が参考になる）。

## 4. OSK 側の使い方（参考）

- 起動時と `NotifyIMActivated("sweetime")` を受けたときに `/sweetime/keyboard` の有無を調べる（Introspect、または `GetState` を呼んでみる）。
  無ければ（古い Sweet IME や他のエンジン）、通常のキー入力だけで動く。小゛゜キーと Undo キーはグレーアウトする。
- `StateChanged` を購読して、Space と Enter のラベル、Undo キーの有効/無効を切り替える。
- 日本語モードで Shift を押してから Space を押したときは、`HalfSpace` を呼ぶ。
- OSK は Shift を keysym（`Shift_L` の press/release）として送らず、英字の state に Shift ビットを立てて送る予定。
  （Sweet IME の `modifier_tap` が、Shift 単独のタップをモード切り替えとして扱うため。）この前提で問題が無いかも確認してほしい。

## 5. 受け入れ条件

1. fcitx5 + Sweet IME 上で、`busctl --user call org.fcitx.Fcitx5 /sweetime/keyboard io.github.sweetime.Keyboard1 GetState` が `(bbb)` を返す。
2. 読みの入力中・変換中・確定後に、`StateChanged` が期待通りの値で届く（`busctl --user monitor` などで確認）。
3. 「か」を入力した直後に `KanaVariant` を呼ぶと「が」になる。
4. 日本語モードで `HalfSpace` を呼ぶと、半角スペースが入る（読みの入力中は、Android 版と同じ挙動になる）。
5. 確定直後に `Undo` を呼ぶと、確定テキストが消えて読みに戻る（SurroundingText 対応のアプリ、例: GTK / Qt のテキスト欄）。
6. IM が `sweetime` でない、またはフォーカスが無いときは、どのメソッドも false を返し、何も起きない。
7. dbus アドオンが無効でも、Sweet IME が今まで通り動く。
8. 可能なら `crates/fcitx5/tests/dbus_harness.py` にテストを追加する。

## 6. 相談したい点

- インターフェース名（`io.github.sweetime.Keyboard1`）とパス（`/sweetime/keyboard`）は、これで良いか。
- メソッドの戻り値（`b` だけで足りるか、`SWEET_RESULT_*` 相当の値を返すべきか）。
- `Undo` の確認方法（SurroundingText が無いクライアントでの扱い）。
