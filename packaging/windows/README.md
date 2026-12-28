# Flying Microwave

[日本語](#日本語) | [English](#english)

## 日本語

### 概要

Flying Microwave は、電子レンジが画面を飛び回る Windows 用のスクリーン セーバーです。古典的な「空飛ぶトースター」のスクリーン セーバーに着想を得た独自の作品で、その作者や権利者とは提携・承認などの関係はありません。ウィンドウや全画面で動くアプリとしても使えます。電子レンジには、いろいろな色と形(小型、背の高いオーブンレンジ、ダイヤルの付いた古い形など)があります。ときどき、小さな電子レンジがついて飛んだり、遠くを大きな電子レンジが横切ったり、すべてが画面の中心を回って飛んだりします。

### 動作環境

- Windows 11(x64)
- arm64 版は提供していません。

### インストール

1. 推奨: ダウンロードしたファイルを検証します。zip ファイルの SHA-256 チェックサムを計算し、リリース ページの `SHA256SUMS.txt` の該当する行と比較してください。PowerShell の場合:

   ```powershell
   Get-FileHash <zip ファイルのパス> -Algorithm SHA256
   ```

2. インストール先にするフォルダー(例: `%LOCALAPPDATA%\Programs\FlyingMicrowave`)を作り、そこに zip ファイルを展開します。ダウンロード フォルダーなどの一時的な場所は避けてください。後でファイルを移動・削除すると、スクリーン セーバーが動作しなくなることがあります。
3. `FlyingMicrowave.scr` を右クリックして [インストール] を選びます。Windows 11 では、先に [その他のオプションを確認] を選ぶ必要がある場合があります。

スクリーン セーバーの設定では、ファイル名のとおり「FlyingMicrowave」と表示されます。

### 設定

スクリーン セーバーの設定を開き、FlyingMicrowave を選んで [設定] をクリックすると、設定画面が開きます。

- Flight: 電子レンジの数(Number of microwaves)、一緒に飛ぶ食べ物の数(Number of food items)、速さ(Speed)、大きさ(Size)、飛び方(Flight style。Tumbling では、それぞれ違う向きで回転しながら飛び、Level では、食べ物も含めてすべて同じ向きで飛びます)。
- Display: フレームレートの上限(Frame rate limit)、表示するモニター(Monitors。Primary only では、ほかのモニターは黒で覆います)、すべてのモニターを 1 つの空間にするか(One space。All monitors のときに選べます。オンでは、電子レンジと食べ物がモニターからモニターへ飛び移ります)、マウスの感度(Mouse sensitivity。終わらせるのに必要なマウスの移動の量)、電子レンジの表示(Show LED display。オフでは、電子レンジの表示は消え、タイマーも動きません)、時計の形式(Clock format。24-hour または 12-hour。12-hour では、午後は左下の点が光ります)、電子レンジの表示に出すもの(LED display。Clock は時刻です。Timer は数秒からのカウントダウンで、0 になると End を出し、食べ物が 1 つ飛び出します。Mixed では、電子レンジごとに時刻かタイマーのどちらかを出します)、時間帯で変わる背景(Time-of-day background。オンでは、背景の色が時刻に応じて、夜、夜明け、昼、夕方とゆっくり変わります。夜は電子レンジの本体と食べ物も暗くなり、庫内の明かり、ターンテーブル、LED が浮かびます。オフでは、いつも夜の色です)。
- Extras: 季節のテーマ(Seasonal themes。オンでは、いくつかの日と時刻に特別な演出があります。1 月 1 日から 3 日までは、時刻を出している電子レンジの表示が、時刻と西暦の年を 5 秒ごとに交互に出します。12 月 31 日の 23 時 59 分からは、表示が 0 時までの残りの秒を出し、0 時に End を出します。朝、昼、夜で飛ぶ食べ物の割合が変わり、金曜の夜はポップコーンが多くなります。月曜と、2 時間動かしたあとは、すべてが少しゆっくり飛びます。2 時間動かしたあとは、電子レンジと食べ物も少し暗くなります)。
- About: 版、ライセンス、プロジェクトの URL、依存しているライブラリのライセンス表記。

[OK] で保存し、[Cancel] で変更を捨てます。[Defaults] で既定値に戻します。設定は `%APPDATA%\FlyingMicrowave\config.toml` に保存され、次にスクリーン セーバーが起動したときから使われます。

### アプリとして動かす

`FlyingMicrowave.exe` をダブルクリックすると、電子レンジがウィンドウの中を飛ぶアプリとして動きます。スクリーン セーバーとしてインストールしなくても使えます。設定は、スクリーン セーバーと同じ設定ファイルを使います(Monitors、One space、Mouse sensitivity は、アプリでは使いません。全画面は、ウィンドウのあるモニターだけを覆います)。

- F11 キーで全画面に切り替えます。もう一度 F11 キーを押すか、Esc キーを押すと、ウィンドウに戻ります。
- S キーで設定画面を開きます(全画面のときは、先にウィンドウに戻ります)。設定画面を閉じると、保存した設定がアプリに反映されます。
- ウィンドウを閉じると終わります。キーやマウスの操作では終わりません。
- 全画面のあいだは、ディスプレイの電源が切れないようにします。マウス ポインターは、マウスを動かしたあと 3 秒間だけ表示します。
- コマンド ラインで `FlyingMicrowave.exe --fullscreen` と起動すると、全画面で始まります。

### アンインストール

1. スクリーン セーバーの設定を開き、別のスクリーン セーバー(または「(なし)」)を選びます。
2. インストールの手順 2 で作ったフォルダーを削除します(既存のフォルダーに展開した場合は、zip から展開したファイルだけを削除します)。
3. 必要なら、設定のフォルダー(`%APPDATA%\FlyingMicrowave`)と、一時フォルダーの診断用のログ(`%TEMP%\flying-microwave.log`)も削除します。

### 既知の制限

- これらのファイルにはコード署名がありません。Windows の SmartScreen が警告を表示することがあり、Smart App Control が強制モードの環境ではブロックされる可能性が高いです。
- 管理されている PC では、グループ ポリシーによってスクリーン セーバーを選べない場合があります。
- スクリーン セーバーの画面が前面に出なかった場合は、キーを押しても終わりません。押したキーが、画面の後ろにあるアプリに届くことがあります。その場合は、マウスを動かすかクリックして終わらせてください。
- 設定画面は、スクリーン リーダーに対応していません。About のプロジェクトの URL は文字として表示し、クリックしても開きません。
- 設定画面やアプリを開けないとき(GPU が使えないときや、描画の準備が 15 秒で終わらないときなど)は、メッセージを表示して終了します。
- 新しい版で保存した設定ファイルを、この版の設定画面で保存すると、この版が知らない項目は消えます。保存の前に、設定画面の中で警告します。
- スクリーン セーバーの全画面では、設定ファイルの読み込みに 0.5 秒より長くかかったときは、その回は既定の設定で動きます。

### プライバシー

このプログラムはネットワークを使用せず、データの収集や送信(テレメトリ)も行いません。不具合の調査のため、一時フォルダーに診断用のログ(`%TEMP%\flying-microwave.log`。1MB まで)を書きます。ログには、起動の情報、終了の理由と、PC の構成(GPU の名前とドライバーの版、モニターの位置と大きさ)が含まれます。文書などの利用者のデータは書かず、ログをどこかへ送信することもありません。

### ライセンス

Flying Microwave は MIT ライセンスで公開しています(`LICENSE.txt` を参照)。第三者のコンポーネントのライセンスは `THIRD-PARTY-LICENSES.txt` に記載しています。実行ファイルに組み込まれるソフトウェア部品と、そのコードを生成する部品の一覧(SBOM。`THIRD-PARTY-LICENSES.txt` と同じ範囲)を、SPDX 2.3 の形式で `FlyingMicrowave-<版>-windows-x64.spdx.json` に記載しています。どれも zip に同梱しています。

### ヘルプ

質問、不具合の報告、最新のリリースは、次のページにあります。不具合を報告するときは、診断用のログを添えてください。報告は公開されるため、添える前にログの内容を確かめてください。

- プロジェクト: <https://github.com/suchi/flying-microwave>
- 不具合の報告: <https://github.com/suchi/flying-microwave/issues>

## English

### What it is

Flying Microwave is a Windows screen saver in which microwave ovens fly across your screen. It is inspired by the classic flying-toaster screen savers, and is an independent work that is not affiliated with or endorsed by their creators or rights holders. It can also be run as an app, in a window or in full screen. The microwaves come in several colors and shapes (a compact one, a tall oven range, an old one with dials, and more).

### Requirements

- Windows 11 (x64)
- No arm64 build is provided.

### Install

1. Recommended: verify the download. Compute the SHA-256 checksum of the zip file and compare it with the matching line in `SHA256SUMS.txt` on the release page. In PowerShell:

   ```powershell
   Get-FileHash <path to the zip file> -Algorithm SHA256
   ```

2. Create a folder that you will keep, for example `%LOCALAPPDATA%\Programs\FlyingMicrowave`, and extract the zip file there. Avoid temporary places such as the Downloads folder. If you move or delete the file later, the screen saver may stop working.
3. Right-click `FlyingMicrowave.scr` and choose Install. On Windows 11, you may need to choose "Show more options" first.

In Screen Saver Settings, the screen saver is listed as "FlyingMicrowave" (the name of the file).

### Settings

Open Screen Saver Settings, select FlyingMicrowave, and click Settings to open the settings dialog.

- Flight: the number of microwaves, the number of food items flying with them, their speed, their size, and the flight style (with "Tumbling", each one tumbles in its own way; with "Level", all of them, the food included, face the same way).
- Display: the frame rate limit, the monitors to use (with "Primary only", the other monitors are covered in black), whether all the monitors make one space (One space, available with "All monitors"; when it is on, the microwaves and the food cross from one monitor to the next), the mouse sensitivity (how far the mouse must move to end the screen saver), the display of the microwaves (Show LED display; when it is off, the display stays dark and no timer runs), the clock format (Clock format: 24-hour or 12-hour; with 12-hour, the dot at the lower left lights in the afternoon), what the display of the microwaves shows (LED display: Clock shows the time; Timer counts down from a few seconds, shows End at zero, and a food item pops out; Mixed shows the time on some microwaves and a timer on the others), and the background (Time-of-day background; when it is on, the background color slowly changes with the time of day through night, dawn, day, and dusk, and at night the body of the microwaves and the food also dim, so that the light inside, the turntable, and the LED display stand out; when it is off, it stays the night color).
- Extras: seasonal themes (Seasonal themes; when it is on, some days and times have special touches: from January 1 to 3, the microwaves that show the time switch between the time and the year every five seconds; from 23:59 on December 31, the displays count down the seconds to midnight and show End at midnight; the mix of food changes in the morning, at noon, and in the evening, with more popcorn on Friday evenings; on Mondays and after two hours of running, everything flies a little more slowly, and after two hours the microwaves and the food also dim a little).
- About: the version, the license, the project URL, and the license notices of the libraries it depends on.

Click OK to save, or Cancel to discard your changes. Defaults restores the default values. The settings are saved to `%APPDATA%\FlyingMicrowave\config.toml` and are used from the next time the screen saver starts.

### Run as an app

Double-click `FlyingMicrowave.exe` to run it as an app, with the microwaves flying in a window. You do not need to install it as a screen saver for this. The app reads the same settings file as the screen saver (Monitors, One space and Mouse sensitivity do not apply to the app; full screen covers only the monitor the window is on).

- Press F11 to switch to full screen. Press F11 again, or Esc, to go back to the window.
- Press S to open the settings window (in full screen, the app goes back to the window first). When you close the settings window, the app uses the settings you saved.
- Close the window to exit. Keys and the mouse do not end the app.
- While in full screen, the app keeps the display from turning off. The mouse pointer is shown only for 3 seconds after you move the mouse.
- To start in full screen, run `FlyingMicrowave.exe --fullscreen` from a command line.

### Uninstall

1. Open Screen Saver Settings and select another screen saver (or "(None)").
2. Delete the folder you created in step 2 of Install (or, if you used an existing folder, only the files extracted from the zip).
3. If you like, also delete the settings folder (`%APPDATA%\FlyingMicrowave`) and the diagnostic log in your temporary folder (`%TEMP%\flying-microwave.log`).

### Known limitations

- The files are not code-signed. Windows SmartScreen may show a warning, and Smart App Control in enforcement mode is likely to block it.
- Group Policy on managed PCs may prevent you from choosing a screen saver.
- If the screen saver could not come to the front, pressing a key does not end it, and the key may reach the app behind the screen. In that case, move or click the mouse to end it.
- The settings window does not support screen readers. The project URL in the About tab is shown as text and does not open when clicked.
- If the settings window or the app cannot be opened (for example, when no GPU is available, or when the preparation for drawing does not finish within 15 seconds), a message is shown and the program exits.
- If you save, in this version's settings window, a settings file that a newer version wrote, the items this version does not know are removed. The settings window warns you before saving.
- When the screen saver runs in full screen, if reading the settings file takes longer than 0.5 seconds, it uses the default settings that time.

### Privacy

This program does not use the network and does not collect or send any data (no telemetry). To help investigate problems, it writes a diagnostic log to your temporary folder (`%TEMP%\flying-microwave.log`, up to 1 MB). The log contains startup information, the reason for exiting, and details of your PC's configuration (the GPU name and driver version, and the positions and sizes of your monitors). It does not record your documents or other user data, and it is never sent anywhere.

### License

Flying Microwave is released under the MIT License (see `LICENSE.txt`). The licenses of third-party components are listed in `THIRD-PARTY-LICENSES.txt`. The software components built into the executable, and those that generate its code, are listed (an SBOM, covering the same components as `THIRD-PARTY-LICENSES.txt`) in SPDX 2.3 format in `FlyingMicrowave-<version>-windows-x64.spdx.json`. All of these files are included in the zip.

### Help

Questions, bug reports, and the latest release are on the following pages. When you report a bug, please attach the diagnostic log. Reports are public, so check the contents of the log before you attach it.

- Project: <https://github.com/suchi/flying-microwave>
- Bug reports: <https://github.com/suchi/flying-microwave/issues>
