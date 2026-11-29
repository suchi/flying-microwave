# ADR-0031: cargoのglobal-min-publish-ageで、版を選ぶときにも7日の待ちをかける

- ステータス: 採用
- 日付: 2026-11-29

## 背景

[ADR-0030](0030-cooldown-on-everything-brought-in.md)は、Rustの依存の7日の待ちを、Dependabotの`cooldown`と、CIとリリースの`scripts/check_publish_age.py`で守るとした。手元でcargoが版を選ぶとき(`cargo update`、依存の追加)には待ちがかからず、7日に満たない版がロックファイルに入ってから、CIの検査で見つかる。

Dependabotの更新のPR(PR #114)で、直接の依存の更新に伴って、間接の依存`toml_parser`が公開から3日の1.1.7に上がり、CIの検査が失敗した。cargo 1.100で、公開からの期間で版を選ぶ設定が安定版になった(安定版のcargoの文書の不安定機能のページに「Minimum publish-age configuration for dependency resolution was stabilized in Rust 1.100.」とある)。Rust 1.100.0の配布の情報(`static.rust-lang.org`の`channel-rust-1.100.0.toml`)の`date`は2026-11-12で、7日の待ちを過ぎている。

## 決定

- `rust-toolchain.toml`の版を1.100.0に上げ、`.cargo/config.toml`の`[registry]`に`global-min-publish-age = "7 days"`を置く。cargoは、公開から7日に満たない版を、新しく版を選ぶときに選ばない(cargoの文書のリゾルバの章。`resolver.incompatible-publish-age`の既定の`deny`)。
- CIとリリースの`check_publish_age.py`は残す。この設定は`Cargo.lock`にすでにある版には効かず(リゾルバの章「unless they already exist in the `Cargo.lock` file」)、1.100より前のcargoは設定を無視するため。
- Dependabotの更新のPRで、間接の依存が7日に満たないときは(この設定が効かなかった場合)、CIの検査を失敗にするまま残し、7日たったら失敗したジョブを再実行する([計画0007](../plans/0007-supply-chain-cooldown.md)のD-8)。

選ばなかった案:

- Dependabotの更新のPRでは検査を警告だけにする: マージすると7日に満たない版が`main`に入り、AGENTS.mdの規則(間接の依存も7日以上)と合わない。
- 設定を置かず、検査だけに頼る(いまのまま): 手元で版を選ぶたびに、検査の失敗から版を選び直す手間が残る。

## 結果

- メリット: 手元で`cargo update`や依存の追加をしても、7日に満たない版を選ばない。2026-11-29に、設定のあるときは`cargo update -p toml_parser --dry-run`が1.1.6(公開から7日以上)を、ないときは1.1.7(公開から4日)を選ぶことを確かめた。
- Dependabotの更新への効き方: Dependabotは、更新用のイメージのcargoではなく、リポジトリの`rust-toolchain.toml`の版のツールチェーンを入れて使う。このリポジトリのDependabotのcargoの更新ジョブ(実行46192935985、2026-11-29 06:42 JST)のログで、イメージ(dependabot-coreの`cargo/Dockerfile`は`rust:1.99.0-bookworm`)の版ではなく、`rust-toolchain.toml`の1.99.1のcargoとrustcを`static.rust-lang.org`から取得していることを確かめた。dependabot-coreの`main`のソースでは、更新の判定(`cargo/lib/dependabot/cargo/update_checker/version_resolver.rb`の333〜339行)と更新(`file_updater/lockfile_updater.rb`の433行)の前に、`rust-toolchain`と`.cargo/config.toml`を作業場所に書き出し、`sanitize_cargo_config`が消すのは`credential-provider`だけである(`cargo/lib/dependabot/cargo/helpers.rb`)。cargo 1.100は`registry.global-min-publish-age`を使う(cargoの文書の設定のページの「MSRV: Respected as of 1.100+」)。そのため、1.100.0に上げたあとのDependabotの更新にも、この設定が効く。
- デメリット・受け入れたトレードオフ: 直接の依存の新しい版が、7日に満たない間接の依存の版を必要とするときの、Dependabotの更新の結果は確かめていない。更新の判定は`cargo update -p <依存> -vv`を`--precise`なしで実行し(`version_resolver.rb`の297〜300行)、新しすぎる版はエラーにならずに候補から外れる(cargoの文書のリゾルバの章。`deny`は「ignore these versions unless they already exist in the Cargo.lock」)ため、7日を満たす組み合わせで選べる古めの版でPRが作られるか、更新なしとして扱われると見込む(推測)。手元では、cargo 1.100.0で新しすぎる版を`--precise`で指定すると、「version 1.1.7+spec-1.1.0 is too new (published 4 days ago, minimum age 7 days)」で失敗することを、2026-11-29に確かめた。1.100より前のcargoは、この設定を`warning: ignoring registry.global-min-publish-age without -Zmin-publish-age`と警告して無視し、エラーにはしない(2026-11-29に、1.99.1のcargoで確かめた)。マージのあとの最初のDependabotのcargoの更新ジョブのログで、1.100.0のツールチェーンを入れたことと、更新のPRの間接の依存が7日以上の版になったことを確かめて、[計画0007](../plans/0007-supply-chain-cooldown.md)に記録する。
- 将来の見直し条件: Dependabotの更新でこの設定が効かないことが分かったとき(上の確かめ方で)は、計画0007のD-8のとおり、更新のPRのCIの失敗を残して7日後に再実行する扱いに戻り、扱いを見直す。
