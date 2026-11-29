# ADR-0031: cargoのglobal-min-publish-ageで、版を選ぶときにも7日の待ちをかける

- ステータス: 採用
- 日付: 2026-11-29

## 背景

[ADR-0030](0030-cooldown-on-everything-brought-in.md)は、Rustの依存の7日の待ちを、Dependabotの`cooldown`と、CIとリリースの`scripts/check_publish_age.py`で守るとした。手元でcargoが版を選ぶとき(`cargo update`、依存の追加)には待ちがかからず、7日に満たない版がロックファイルに入ってから、CIの検査で見つかる。

Dependabotの更新のPR(PR #114)で、直接の依存の更新に伴って、間接の依存`toml_parser`が公開から3日の1.1.7に上がり、CIの検査が失敗した。cargo 1.100で、公開からの期間で版を選ぶ設定が安定版になった(安定版のcargoの文書の不安定機能のページに「Minimum publish-age configuration for dependency resolution was stabilized in Rust 1.100.」とある)。Rust 1.100.0の配布の情報(`static.rust-lang.org`の`channel-rust-1.100.0.toml`)の`date`は2026-11-12で、7日の待ちを過ぎている。

## 決定

- `rust-toolchain.toml`の版を1.100.0に上げ、`.cargo/config.toml`の`[registry]`に`global-min-publish-age = "7 days"`を置く。cargoは、公開から7日に満たない版を、新しく版を選ぶときに選ばない(cargoの文書のリゾルバの章。`resolver.incompatible-publish-age`の既定の`deny`)。
- CIとリリースの`check_publish_age.py`は残す。この設定は`Cargo.lock`にすでにある版には効かず(リゾルバの章「unless they already exist in the `Cargo.lock` file」)、1.100より前のcargoは設定を無視するため。
- Dependabotの更新のPRで、間接の依存が7日に満たないときは、CIの検査を失敗にするまま残し、7日たったら失敗したジョブを再実行する([計画0007](../plans/0007-supply-chain-cooldown.md)のD-8)。

選ばなかった案:

- Dependabotの更新のPRでは検査を警告だけにする: マージすると7日に満たない版が`main`に入り、AGENTS.mdの規則(間接の依存も7日以上)と合わない。
- 設定を置かず、検査だけに頼る(いまのまま): 手元で版を選ぶたびに、検査の失敗から版を選び直す手間が残る。

## 結果

- メリット: 手元で`cargo update`や依存の追加をしても、7日に満たない版を選ばない。2026-11-29に、設定のあるときは`cargo update -p toml_parser --dry-run`が1.1.6(公開から7日以上)を、ないときは1.1.7(公開から4日)を選ぶことを確かめた。
- デメリット・受け入れたトレードオフ: Dependabotの更新には、いまは効かない。Dependabotは`.cargo/config.toml`を置いて`cargo update`を実行するが(dependabot-coreの`cargo/lib/dependabot/cargo/file_fetcher.rb`と`file_updater/lockfile_updater.rb`)、更新に使うcargoは更新用のイメージの版で、dependabot-coreの`main`の`cargo/Dockerfile`は`rust:1.99.0`を使っている(本番の版は確かめていない)。1.99のcargoは、この設定を`warning: ignoring registry.global-min-publish-age without -Zmin-publish-age`と警告して無視し、エラーにはしない(2026-11-29に、1.99.1のcargoで確かめた)。
- 将来の見直し条件: Dependabotの更新用のイメージのcargoが1.100以上になり、更新のPRで間接の依存も7日以上の版になることを確かめたら、Dependabotの更新のPRの扱いを見直す。
