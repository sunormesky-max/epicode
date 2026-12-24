# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [3.2.4](https://github.com/sunormesky-max/epicode/compare/v3.2.3...v3.2.4) (2026-12-24)


### Bug Fixes

* **retrieval:** keep superseded, quarantined and expired memories out of every read path ([#520](https://github.com/sunormesky-max/epicode/issues/520)) ([e9c384a](https://github.com/sunormesky-max/epicode/commit/e9c384a8282d93bda37b7dcb718924399aac52d6))

## [3.2.3](https://github.com/sunormesky-max/epicode/compare/v3.2.2...v3.2.3) (2026-12-16)


### Bug Fixes

* **engine:** the 4D diffusion adds in cell-id order; walk orders behind switches ([#490](https://github.com/sunormesky-max/epicode/issues/490)) ([a615f33](https://github.com/sunormesky-max/epicode/commit/a615f3356a55459d5f033ef8591aa59ff4105b5b))

## [3.2.2](https://github.com/sunormesky-max/epicode/compare/v3.2.1...v3.2.2) (2026-12-15)


### Bug Fixes

* **engine:** a word match no longer retires saved knowledge or rules in force ([#488](https://github.com/sunormesky-max/epicode/issues/488)) ([97c779d](https://github.com/sunormesky-max/epicode/commit/97c779d3b6f3a9bbef4ceea3d8e9d962fc698b16))

## [3.2.1](https://github.com/sunormesky-max/epicode/compare/v3.2.0...v3.2.1) (2026-12-15)


### Bug Fixes

* **engine:** the relation walks keep the stored order ([#485](https://github.com/sunormesky-max/epicode/issues/485)) ([6687aae](https://github.com/sunormesky-max/epicode/commit/6687aae51363b05606de38d9981ca26871d91831))

## [3.2.0](https://github.com/sunormesky-max/epicode/compare/v3.1.4...v3.2.0) (2026-12-15)


### Features

* **engine:** the diffusion weight of the 4D channel is an account dial ([#482](https://github.com/sunormesky-max/epicode/issues/482)) ([f5bb286](https://github.com/sunormesky-max/epicode/commit/f5bb2862c4e3a4fbfe498818c00e8011cf14e742))


### Bug Fixes

* **engine:** a retired rule is no longer served as a hard constraint ([#483](https://github.com/sunormesky-max/epicode/issues/483)) ([7bfc036](https://github.com/sunormesky-max/epicode/commit/7bfc0364d33bf3a285b624efab91066938d91c4b))
* **engine:** retrieval answers keep one order across restarts ([#480](https://github.com/sunormesky-max/epicode/issues/480)) ([2e3af85](https://github.com/sunormesky-max/epicode/commit/2e3af854088c733e801145ef87db71639b39c7bb)), closes [#468](https://github.com/sunormesky-max/epicode/issues/468)

## [3.1.4](https://github.com/sunormesky-max/epicode/compare/v3.1.3...v3.1.4) (2026-12-15)


### Bug Fixes

* **engine:** a declared project's name is not lent to neighbouring memories ([#478](https://github.com/sunormesky-max/epicode/issues/478)) ([cfe4691](https://github.com/sunormesky-max/epicode/commit/cfe469133f379c08802ad508bc5adb378f185620))
* **engine:** keep saved knowledge out of the consolidation cycle's retirement ([#477](https://github.com/sunormesky-max/epicode/issues/477)) ([3aa1022](https://github.com/sunormesky-max/epicode/commit/3aa102293fa22c5504fbda094b10d1aa35bbfe5c))

## [3.1.3](https://github.com/sunormesky-max/epicode/compare/v3.1.2...v3.1.3) (2026-12-11)


### Bug Fixes

* **context:** cut old states to a head and keep architecture notes out of the decisions list ([#475](https://github.com/sunormesky-max/epicode/issues/475)) ([a550d4c](https://github.com/sunormesky-max/epicode/commit/a550d4cfc65126d58af78971233ad303a39b155e))

## [3.1.2](https://github.com/sunormesky-max/epicode/compare/v3.1.1...v3.1.2) (2026-12-11)


### Bug Fixes

* **context:** leave stale sessions and tagged memories out of the narrative ([#473](https://github.com/sunormesky-max/epicode/issues/473)) ([83cdf74](https://github.com/sunormesky-max/epicode/commit/83cdf747cce2b2789ef3306ff03b458704c5867a))

## [3.1.1](https://github.com/sunormesky-max/epicode/compare/v3.1.0...v3.1.1) (2026-12-11)


### Bug Fixes

* **context:** give a load the current picture, not stale noise ([#471](https://github.com/sunormesky-max/epicode/issues/471)) ([2989c0d](https://github.com/sunormesky-max/epicode/commit/2989c0d9d927f2a6d6cc2207d723b33bffe1e81b))

## [3.1.0](https://github.com/sunormesky-max/epicode/compare/v3.0.1...v3.1.0) (2026-12-11)


### Features

* **context:** make saved project knowledge loadable and give it a current state ([#469](https://github.com/sunormesky-max/epicode/issues/469)) ([68a7a68](https://github.com/sunormesky-max/epicode/commit/68a7a68925242838bff5d469d7667e24260d6d7f))

## [3.0.1](https://github.com/sunormesky-max/epicode/compare/v3.0.0...v3.0.1) (2026-12-10)


### Bug Fixes

* **hnsw:** choose the extra start points of a search so every process agrees ([#466](https://github.com/sunormesky-max/epicode/issues/466)) ([05fa13d](https://github.com/sunormesky-max/epicode/commit/05fa13dc6b96fd1b8acec2eb8f4b565c4d07b58e)), closes [#451](https://github.com/sunormesky-max/epicode/issues/451)

### Dependencies

* frontend: autoprefixer 10.4.23 → 10.7.1 ([#457](https://github.com/sunormesky-max/epicode/pull/457)), recharts 3.10.1 → 3.11.3 ([#456](https://github.com/sunormesky-max/epicode/pull/456)), @types/node 26.6.6 → 26.6.11 ([#454](https://github.com/sunormesky-max/epicode/pull/454)), globals 17.14.0 → 17.15.0 ([#453](https://github.com/sunormesky-max/epicode/pull/453)); guard: ureq 3.5.2 → 3.6.0 ([#452](https://github.com/sunormesky-max/epicode/pull/452))

## [3.0.0](https://github.com/sunormesky-max/epicode/compare/v2.15.9...v3.0.0) (2026-12-10)


### ⚠ BREAKING CHANGES

* cut the library, the skills, L0 and the self-management loops ([#462](https://github.com/sunormesky-max/epicode/issues/462))

### Features

* cut the library, the skills, L0 and the self-management loops ([#462](https://github.com/sunormesky-max/epicode/issues/462)) ([59d9428](https://github.com/sunormesky-max/epicode/commit/59d94287d54903edcb56637c3b40f9a1ac895a91))

### Upgrade notes

3.0.0 is the pruning release. What stays is the memory core — remember, search, recall, decay and promotion by use — and the maintenance loop that keeps the store healthy. The features built around it are gone.

* **MCP.** `tools/list` advertises 7 tools covering 30 operations (memory, identity, context, pattern, workspace, space, system); flat tool names stay callable, and `EPICODE_MCP_CATALOG=full` restores the flat listing. The `library`, `skill`, `task`, `action`, `drive` and `worker` tools are gone, and so is `memory_ask`. `/.well-known/mcp/discovery.json` lists what remains.
* **REST.** 53 routes instead of 97. Gone: `/v1/library/*`, `/v1/drive/*`, `/v1/skills/*`, `/v1/archive/*`, `/v1/runtime/*`, `/v1/stream*`, `/v1/docs*`, `/v1/ask`, the knowledge cards, the persona import and export, the identity steps, and the LLM-driven self-management routes (`/v1/consciousness/think`, `/v1/wander`, `/v1/digest`).
* **Search modes.** `graph`, `auto` and `fusion` are gone; a retired or unknown mode name resolves to `hybrid`. A request without a mode returns what it returned before.
* **Background work.** No LLM call runs in the background any more and `ENABLE_COGNITIVE` no longer selects a different loop. An empty search no longer writes a `[knowledge-gap]` memory.
* **Environment.** The backend also reads `EPICODE_ADMIN_KEY`, `EPICODE_MASTER_KEY` and `EPICODE_LISTEN_ADDR`, the names `deploy/` had been setting; the `TETRAMEM_*` names keep working.
* **Packages.** The release archive and the Docker image no longer contain the single-user `epicode` binary.
* **Data.** Existing databases are not modified: the tables of the removed features stay as they are, so 2.15.9 can be put back. Stop the librarian service where it runs, since `/v1/library/ingest` is gone; its `library.db` file is neither read nor deleted.
* **Dependencies.** rand 0.9, rusqlite 0.43 (the bundled SQLite stays at 3.54.1) and ureq 3. No request changes on the wire.

## [2.15.9](https://github.com/sunormesky-max/epicode/compare/v2.15.8...v2.15.9) (2026-12-07)


### Bug Fixes

* **deps:** serde_json 1.0.157 for RUSTSEC-2026-0649 and RUSTSEC-2026-0650 ([#441](https://github.com/sunormesky-max/epicode/issues/441)) ([7f95958](https://github.com/sunormesky-max/epicode/commit/7f95958123a825d3f16a2f3b410f28bc0619a4ab))
* **search:** give the LLM rerank its own breaker instead of five timeouts per reset ([#440](https://github.com/sunormesky-max/epicode/issues/440)) ([d5155a2](https://github.com/sunormesky-max/epicode/commit/d5155a29f1d24975921f815af356eb5552f1cc81)), closes [#429](https://github.com/sunormesky-max/epicode/issues/429)

## [2.15.8](https://github.com/sunormesky-max/epicode/compare/v2.15.7...v2.15.8) (2026-12-05)


### Bug Fixes

* **library:** persist the HNSW graph and load it at startup instead of rebuilding ([#437](https://github.com/sunormesky-max/epicode/issues/437)) ([c65ea0f](https://github.com/sunormesky-max/epicode/commit/c65ea0f2690e9bbe3e64e64756827a279bf58a5a)), closes [#436](https://github.com/sunormesky-max/epicode/issues/436)

## [2.15.7](https://github.com/sunormesky-max/epicode/compare/v2.15.6...v2.15.7) (2026-12-05)


### Bug Fixes

* **deps:** rsa 0.10 and minimatch 11.0.10 ([#435](https://github.com/sunormesky-max/epicode/issues/435)) ([2899e96](https://github.com/sunormesky-max/epicode/commit/2899e96e851feb481f26501cf8496353e9148aaa))


### Documentation

* κ plateau, replay check and latency for v2.15.5/2.15.6, embedding budget ([#433](https://github.com/sunormesky-max/epicode/issues/433)) ([4e7801e](https://github.com/sunormesky-max/epicode/commit/4e7801e102a1b81f267a366114da6016dc221545))

## [2.15.6](https://github.com/sunormesky-max/epicode/compare/v2.15.5...v2.15.6) (2026-12-05)


### Bug Fixes

* **vector:** cut embeddings at 768 tokens and bound batch windows by a token budget ([#427](https://github.com/sunormesky-max/epicode/issues/427)) ([f1735cc](https://github.com/sunormesky-max/epicode/commit/f1735cc46f2bf1034b1cdc3c096ae27ae9cf1fd4))

## [2.15.5](https://github.com/sunormesky-max/epicode/compare/v2.15.4...v2.15.5) (2026-12-05)


### Bug Fixes

* **search:** ASCII labels bridge on word boundaries, not as substrings ([#425](https://github.com/sunormesky-max/epicode/issues/425)) ([1518096](https://github.com/sunormesky-max/epicode/commit/1518096361f50ab2cdf731795bcf8b515d423128))
* **space:** one replay order for the 4D space — time anchor, then id ([#426](https://github.com/sunormesky-max/epicode/issues/426)) ([860e7d5](https://github.com/sunormesky-max/epicode/commit/860e7d52570a6b9b6fe2674db1a917f5cf1163d5))


### Documentation

* 4D as the account default — parity evidence, the live switch, and the 13-family MCP catalog ([#423](https://github.com/sunormesky-max/epicode/issues/423)) ([79bd823](https://github.com/sunormesky-max/epicode/commit/79bd823e2e80d010527802480359aefc27bcc023))

## [2.15.4](https://github.com/sunormesky-max/epicode/compare/v2.15.3...v2.15.4) (2026-12-03)


### Bug Fixes

* **search:** the 4D default backfills a short page only, and keeps the Hybrid recall floor ([#421](https://github.com/sunormesky-max/epicode/issues/421)) ([27e8878](https://github.com/sunormesky-max/epicode/commit/27e88780da594cf7c2cbce596f4e5ee2c6d2d149))

## [2.15.3](https://github.com/sunormesky-max/epicode/compare/v2.15.2...v2.15.3) (2026-12-03)


### Bug Fixes

* **search:** the 4D mirror replays in write-history order, like the bench ([#419](https://github.com/sunormesky-max/epicode/issues/419)) ([3735cf8](https://github.com/sunormesky-max/epicode/commit/3735cf86a8d6c57691c898a8307ec9a879ad19f2))

## [2.15.2](https://github.com/sunormesky-max/epicode/compare/v2.15.1...v2.15.2) (2026-12-03)


### Bug Fixes

* **deps:** pin-project-lite 0.2.19 (0.2.17 and 0.2.18 yanked) ([#417](https://github.com/sunormesky-max/epicode/issues/417)) ([dd6ba65](https://github.com/sunormesky-max/epicode/commit/dd6ba659a414eef9cc614f7db5fa202a7d8f09f1))
* **search:** the 4D channel runs the shadow's validated ranking ([#416](https://github.com/sunormesky-max/epicode/issues/416)) ([fc6c536](https://github.com/sunormesky-max/epicode/commit/fc6c536169c34fe6124e6258de30bdcedcaffff1))

## [2.15.1](https://github.com/sunormesky-max/epicode/compare/v2.15.0...v2.15.1) (2026-12-01)


### Bug Fixes

* **search:** space4 slices the space at the request's as_of, not at now ([#414](https://github.com/sunormesky-max/epicode/issues/414)) ([8c53af5](https://github.com/sunormesky-max/epicode/commit/8c53af5905ff640078a984fe1f8c64811b1ab8c2))

## [2.15.0](https://github.com/sunormesky-max/epicode/compare/v2.14.0...v2.15.0) (2026-12-01)


### Features

* **mcp:** 13 family tools over the 70 flat tools as the listed catalog ([#412](https://github.com/sunormesky-max/epicode/issues/412)) ([4ff03a9](https://github.com/sunormesky-max/epicode/commit/4ff03a949538d1ea33288ea4898e6432e0e82d64))
* **search:** 4D live profile - space4 as the account default with hybrid backfill ([#398](https://github.com/sunormesky-max/epicode/issues/398)) ([#411](https://github.com/sunormesky-max/epicode/issues/411)) ([b49ccf6](https://github.com/sunormesky-max/epicode/commit/b49ccf651b1120ff45efcaf718ddaf744ef81ce9))

## [2.14.0](https://github.com/sunormesky-max/epicode/compare/v2.13.1...v2.14.0) (2026-12-01)


### Features

* **search:** S4 M6 — Space4 retrieval channel + text→label bridge ([#407](https://github.com/sunormesky-max/epicode/issues/407)) ([6071ceb](https://github.com/sunormesky-max/epicode/commit/6071cebdbdb32e99c0ebd67a2bf39b8b1c7fcc80))
* **shadow:** S4 M4 — shadow runs the main-repo Space4 engine ([#405](https://github.com/sunormesky-max/epicode/issues/405)) ([376a0d9](https://github.com/sunormesky-max/epicode/commit/376a0d95b70587e1302ff37054b2a09e5917eb87))
* **space:** domain::geo4 4D geometry foundation (S4 M1) ([#399](https://github.com/sunormesky-max/epicode/issues/399)) ([58c380b](https://github.com/sunormesky-max/epicode/commit/58c380b81e91d5bd9808bacda53b5d14a52f1581))
* **space:** domain::port4 — port lattice + occupancy state machine (S4 M2b) ([#403](https://github.com/sunormesky-max/epicode/issues/403)) ([faf1f69](https://github.com/sunormesky-max/epicode/commit/faf1f69bec9c6cbafa0379e49c8eb321ca74e456))
* **space:** domain::space4 — 4D space engine core (S4 M2a) ([#402](https://github.com/sunormesky-max/epicode/issues/402)) ([721b72e](https://github.com/sunormesky-max/epicode/commit/721b72ee7f8eb61f941a55544fb13a15b8c4c652))
* **space:** S4 M5a — in-process Space4 mirror behind the grey dial ([#406](https://github.com/sunormesky-max/epicode/issues/406)) ([97004bf](https://github.com/sunormesky-max/epicode/commit/97004bffd0fe939142a7198f008c460d2c57f253))
* **space:** space4 placement family — anchor scan, port seeding, create path ([#404](https://github.com/sunormesky-max/epicode/issues/404)) ([de58af9](https://github.com/sunormesky-max/epicode/commit/de58af9b73e81af47a96840b865422f5cfafcdef))
* **storage:** S4 M3 — core_w column + space4 grey dials + self-healing backfill ([#400](https://github.com/sunormesky-max/epicode/issues/400)) ([16ce709](https://github.com/sunormesky-max/epicode/commit/16ce7095c3dcc0ad43cfe2a60fc5f1519f936340))


### Bug Fixes

* **deps+docs:** LLM_API_KEY as primary env var, drop dashmap dependency ([#383](https://github.com/sunormesky-max/epicode/issues/383)) ([6db454a](https://github.com/sunormesky-max/epicode/commit/6db454a1dfa34b663695074e456236d81eb5b988))
* **deps:** bump url 2.5.9 (RUSTSEC-2026-0592) — unblocks all PRs ([#401](https://github.com/sunormesky-max/epicode/issues/401)) ([5807170](https://github.com/sunormesky-max/epicode/commit/5807170f7cc18933ecddc4e0be525b1e61181670))
* **deps:** react-router 7.18.5, cross-spawn 7.1.2 in the dev toolchain ([#410](https://github.com/sunormesky-max/epicode/issues/410)) ([1cd82c1](https://github.com/sunormesky-max/epicode/commit/1cd82c1b0072cc09d5473806279a440ffaa688d1))
* **security:** picomatch audit exception (build-time-only ReDoS) ([#395](https://github.com/sunormesky-max/epicode/issues/395)) ([d1ef969](https://github.com/sunormesky-max/epicode/commit/d1ef969cf3a1b75d854247ecbb0a4fbcd834c868))


### Documentation

* **mcp:** S4 M9 — register the space4 search mode in the API contracts ([#408](https://github.com/sunormesky-max/epicode/issues/408)) ([ffcaecd](https://github.com/sunormesky-max/epicode/commit/ffcaecd515d63413a6b85a4a11ab5679352b306d))
* **readme:** add project screenshots, fix LLM_API_KEY in the Chinese quick start ([#409](https://github.com/sunormesky-max/epicode/issues/409)) ([5411f56](https://github.com/sunormesky-max/epicode/commit/5411f567a6b102c84e1b91dd90bc46101683d547))

## [2.13.1](https://github.com/sunormesky-max/epicode/compare/v2.13.0...v2.13.1) (2026-11-17)


### Bug Fixes

* **security:** bump minimatch to ^11.0.1 via overrides (dependabot [#88](https://github.com/sunormesky-max/epicode/issues/88)) ([#381](https://github.com/sunormesky-max/epicode/issues/381)) ([e7c47c8](https://github.com/sunormesky-max/epicode/commit/e7c47c89b189c92646d40a3b8c5af1c170eeefa5))

## [2.13.0](https://github.com/sunormesky-max/epicode/compare/v2.12.0...v2.13.0) (2026-11-16)


### Features

* **logging:** S1 query instrumentation — REST + wander into recall_log, opt-in query_text ([#379](https://github.com/sunormesky-max/epicode/issues/379)) ([beb14c6](https://github.com/sunormesky-max/epicode/commit/beb14c698da4312fbdb4f99bc418f2432679eeed))

## [2.12.0](https://github.com/sunormesky-max/epicode/compare/v2.11.0...v2.12.0) (2026-11-15)


### Features

* **shadow:** decrypt per-user AES-GCM labels in memory (S1 blocker cleared) ([#371](https://github.com/sunormesky-max/epicode/issues/371)) ([4578e0e](https://github.com/sunormesky-max/epicode/commit/4578e0ef9363c4919b77110767ab0acb6a4fafae))
* **shadow:** hyperspace-bench (protocol 6.2 geometry bridge) + mirror export ([#377](https://github.com/sunormesky-max/epicode/issues/377)) ([d5808a5](https://github.com/sunormesky-max/epicode/commit/d5808a5b5b8abe85840bcc2726a0e493b07840cd))
* **shadow:** S1 hyperspace shadow integration binary (epicode-hyperspace) ([#370](https://github.com/sunormesky-max/epicode/issues/370)) ([096225a](https://github.com/sunormesky-max/epicode/commit/096225a437b713c38dca68a7016327ecc9ddb91d))
* **wander:** era strategy + EraJump — walk the geological strata of a topic ([#378](https://github.com/sunormesky-max/epicode/issues/378)) ([fef8d76](https://github.com/sunormesky-max/epicode/commit/fef8d76147a20e694e22ed6b83056d7872cd1cfd))


### Documentation

* /v1/wander in API reference endpoint table ([#367](https://github.com/sunormesky-max/epicode/issues/367)) ([c2d4bc8](https://github.com/sunormesky-max/epicode/commit/c2d4bc807a3fae6e74934473bbc6767b5dfbe80c))

## [2.11.0](https://github.com/sunormesky-max/epicode/compare/v2.10.1...v2.11.0) (2026-11-15)


### Features

* **wander:** association lab — REST /v1/wander + frontend chain view ([#365](https://github.com/sunormesky-max/epicode/issues/365)) ([5053407](https://github.com/sunormesky-max/epicode/commit/5053407f4c41d6dbc12c57deda866042f698008c))

## [2.10.1](https://github.com/sunormesky-max/epicode/compare/v2.10.0...v2.10.1) (2026-11-14)


### Bug Fixes

* **dream:** associative replay insight must survive truncation ([#363](https://github.com/sunormesky-max/epicode/issues/363)) ([b1de53f](https://github.com/sunormesky-max/epicode/commit/b1de53f9bf2c05f83f98a0e4bcef8afc1a0318a9))

## [2.10.0](https://github.com/sunormesky-max/epicode/compare/v2.9.0...v2.10.0) (2026-11-14)


### Features

* **dream:** Phase 4.6 associative replay — sleep Hebbian consolidation ([#361](https://github.com/sunormesky-max/epicode/issues/361)) ([376321d](https://github.com/sunormesky-max/epicode/commit/376321d645de4fc2529fe276d31c2a3e22961781))

## [2.9.0](https://github.com/sunormesky-max/epicode/compare/v2.8.0...v2.9.0) (2026-11-14)


### Features

* **wander:** spectral far-jumps — association never starves ([#359](https://github.com/sunormesky-max/epicode/issues/359)) ([923b38c](https://github.com/sunormesky-max/epicode/commit/923b38c0377a8b1a0ee2fd9d8aa2079afaa5bb9a))

## [2.8.0](https://github.com/sunormesky-max/epicode/compare/v2.7.0...v2.8.0) (2026-11-14)


### Features

* **memory:** four-tier free-association wander (memory_wander) ([#358](https://github.com/sunormesky-max/epicode/issues/358)) ([e8f846c](https://github.com/sunormesky-max/epicode/commit/e8f846cd482ae3e3e7a917d634b61d1d83df4284))
* **search:** wire SR spectral grid codes into graph-mode retrieval ([#355](https://github.com/sunormesky-max/epicode/issues/355)) ([22f1700](https://github.com/sunormesky-max/epicode/commit/22f17001ab37a1980f7a8a499128dc2c9c995e0f))


### Documentation

* Neural Architecture section + research roadmap ([#357](https://github.com/sunormesky-max/epicode/issues/357)) ([62792f6](https://github.com/sunormesky-max/epicode/commit/62792f63a885754461f9aa5194092ec8ed7bad3e))

## [2.7.0](https://github.com/sunormesky-max/epicode/compare/v2.6.0...v2.7.0) (2026-11-14)


### Features

* **core:** SR spectral grid codes — multi-scale graph retrieval (P3-2) ([#353](https://github.com/sunormesky-max/epicode/issues/353)) ([c7a82e7](https://github.com/sunormesky-max/epicode/commit/c7a82e7697d475670f7ee7c5b40953fd66ee95cc))

## [2.6.0](https://github.com/sunormesky-max/epicode/compare/v2.5.1...v2.6.0) (2026-11-13)


### Features

* **core:** DG sparse-code pattern separation gates Mem0 supersede (P3-1) ([#351](https://github.com/sunormesky-max/epicode/issues/351)) ([2f67ac0](https://github.com/sunormesky-max/epicode/commit/2f67ac0bdcee06417faff9aeb314361319ab37b3))

## [2.5.1](https://github.com/sunormesky-max/epicode/compare/v2.5.0...v2.5.1) (2026-11-13)


### Bug Fixes

* **dream:** corticalized insight outranks cluster spam in report truncation ([#349](https://github.com/sunormesky-max/epicode/issues/349)) ([10bcd9f](https://github.com/sunormesky-max/epicode/commit/10bcd9f159e56ddefbeb4494643210f188171080))

## [2.5.0](https://github.com/sunormesky-max/epicode/compare/v2.4.1...v2.5.0) (2026-11-13)


### Features

* **dream:** corticalization — cluster digests into the library (P3-3) ([#347](https://github.com/sunormesky-max/epicode/issues/347)) ([22e7788](https://github.com/sunormesky-max/epicode/commit/22e77883259687e6e8964088f1bc0f708da09ecf))

## [2.4.1](https://github.com/sunormesky-max/epicode/compare/v2.4.0...v2.4.1) (2026-11-13)


### Performance Improvements

* **search:** orthogonal signal diet — entity/label decollineared, recency removed (P2-1) ([#345](https://github.com/sunormesky-max/epicode/issues/345)) ([e8bb16f](https://github.com/sunormesky-max/epicode/commit/e8bb16fb8077dc4bce1d6152c312ea54d3ce4752))

## [2.4.0](https://github.com/sunormesky-max/epicode/compare/v2.3.0...v2.4.0) (2026-11-11)


### Features

* **core:** derived importance — single truth, no decay write-back (P1-3) ([#342](https://github.com/sunormesky-max/epicode/issues/342)) ([d14e0e6](https://github.com/sunormesky-max/epicode/commit/d14e0e6e7132631ce45c7fa9b7c6229b02ad0e0c))

## [2.3.0](https://github.com/sunormesky-max/epicode/compare/v2.2.2...v2.3.0) (2026-11-11)


### Features

* **kg:** CJK bigram entities + degree-cap LRU eviction (P2 batch) ([#339](https://github.com/sunormesky-max/epicode/issues/339)) ([c3e1ed6](https://github.com/sunormesky-max/epicode/commit/c3e1ed6a5da68568dcacee88efab940e59acb421))

## [2.2.2](https://github.com/sunormesky-max/epicode/compare/v2.2.1...v2.2.2) (2026-11-11)


### Performance Improvements

* **space:** placement O(27k) + entropy sampling cap + single HNSW build ([#329](https://github.com/sunormesky-max/epicode/issues/329)) ([fe69374](https://github.com/sunormesky-max/epicode/commit/fe693745e2373c13cc1c0be1634f41f2ee7c5ee3))

## [2.2.1](https://github.com/sunormesky-max/epicode/compare/v2.2.0...v2.2.1) (2026-11-09)


### Bug Fixes

* **kg:** session chain priority + candidate budget + flush cadence ([#327](https://github.com/sunormesky-max/epicode/issues/327)) ([8aa3019](https://github.com/sunormesky-max/epicode/commit/8aa3019e976281ceffe386611b0211aa7f12c054))

## [2.2.0](https://github.com/sunormesky-max/epicode/compare/v2.1.1...v2.2.0) (2026-11-09)


### Features

* **core:** close plasticity/exploration/constitution loops (P0 research fixes) ([#323](https://github.com/sunormesky-max/epicode/issues/323)) ([91cdbe0](https://github.com/sunormesky-max/epicode/commit/91cdbe0d1cacd9d509712d8fa82fffbc332a4a61))
* **core:** port reconciliation + multi-path link candidates (P1 batch 2) ([#325](https://github.com/sunormesky-max/epicode/issues/325)) ([0c0237e](https://github.com/sunormesky-max/epicode/commit/0c0237e91a4a2fa7afe3e12a553bd67386a6ab02))
* **core:** successor semantics + reversible fission (P1 batch 1) ([#324](https://github.com/sunormesky-max/epicode/issues/324)) ([968c250](https://github.com/sunormesky-max/epicode/commit/968c250973c3e6a9bd2593293424f096e33df651))
* **search:** spatial cluster boost + pulse noise edge threshold ([#322](https://github.com/sunormesky-max/epicode/issues/322)) ([b46dc3c](https://github.com/sunormesky-max/epicode/commit/b46dc3c3ac29b06fe40feb7b0d09a7b48c23b766))

## [2.1.1](https://github.com/sunormesky-max/epicode/compare/v2.1.0...v2.1.1) (2026-11-07)


### Bug Fixes

* **deps:** batch dependency update (recharts 3, rusqlite 0.41, uuid 1.29, parking_lot 0.13, Rust latest) ([#319](https://github.com/sunormesky-max/epicode/issues/319)) ([ad47162](https://github.com/sunormesky-max/epicode/commit/ad471627fbcd1bb42bd6af63847bc53a9c656d92))

## [2.1.0](https://github.com/sunormesky-max/epicode/compare/v2.0.0...v2.1.0) (2026-11-01)


### Features

* **footer:** cross-link the docs mirror site ([#306](https://github.com/sunormesky-max/epicode/issues/306)) ([0bf6da3](https://github.com/sunormesky-max/epicode/commit/0bf6da36c8620b085d1c9835c4c4b60d94aca19b))


### Bug Fixes

* **ci:** pin release binary builds to ubuntu-24.04 ([#304](https://github.com/sunormesky-max/epicode/issues/304)) ([252498f](https://github.com/sunormesky-max/epicode/commit/252498fa1b331218dd5da80698c121011c2fd848))
* **deps:** adapt to aes-gcm 0.11 and ort 2.0.0-rc.15 API changes ([#307](https://github.com/sunormesky-max/epicode/issues/307)) ([38da328](https://github.com/sunormesky-max/epicode/commit/38da328eed95ab495f16f3fe13aa91a886171ade))
* use CARGO_PKG_VERSION for startup banner instead of hardcoded strings ([#308](https://github.com/sunormesky-max/epicode/issues/308)) ([4e5a6ed](https://github.com/sunormesky-max/epicode/commit/4e5a6edaedce0b30055c018e0c546dc9e88b5706))

## [2.0.0](https://github.com/sunormesky-max/epicode/compare/v1.10.0...v2.0.0) (2026-10-30)


### ⚠ BREAKING CHANGES

* **pulse:** 删除未挂路由的 Pulse 死代码 / remove dead Pulse handler and docs ([#287](https://github.com/sunormesky-max/epicode/issues/287))
* **memory:** 统一删除语义——REST 删除改为永久删除，遗忘保持可恢复 / unify delete semantics ([#274](https://github.com/sunormesky-max/epicode/issues/274))

### Features

* **memory:** 统一删除语义——REST 删除改为永久删除，遗忘保持可恢复 / unify delete semantics ([#274](https://github.com/sunormesky-max/epicode/issues/274)) ([b56eb15](https://github.com/sunormesky-max/epicode/commit/b56eb15d9607255bef7825bf7c8233fa64b33cd9))


### Bug Fixes

* **deps:** restore security audit baseline across all lockfiles ([#301](https://github.com/sunormesky-max/epicode/issues/301)) ([58622c2](https://github.com/sunormesky-max/epicode/commit/58622c2f260eb96b0d9543853976f26b7aa56ee8))
* **storage:** preserve rows that left memory space in tetrahedrons_archive ([#303](https://github.com/sunormesky-max/epicode/issues/303)) ([5de6c0a](https://github.com/sunormesky-max/epicode/commit/5de6c0ac932787fb1e3020907280e5c73ecee8c6))


### Documentation

* 统一执行者手册 + 握手指向 + 手册防腐 CI（叠在 [#274](https://github.com/sunormesky-max/epicode/issues/274) 上） ([#286](https://github.com/sunormesky-max/epicode/issues/286)) ([f2c78ba](https://github.com/sunormesky-max/epicode/commit/f2c78ba55be4fec2515516053261e4790e09636b))


### Miscellaneous

* **pulse:** 删除未挂路由的 Pulse 死代码 / remove dead Pulse handler and docs ([#287](https://github.com/sunormesky-max/epicode/issues/287)) ([dfa12e1](https://github.com/sunormesky-max/epicode/commit/dfa12e19ebee23009775d2d982c056153ad3e7d6))

## [1.10.0](https://github.com/sunormesky-max/epicode/compare/v1.9.2...v1.10.0) (2026-10-17)


### Features

* **observability:** 召回/结果日志 recall_log + outcome_event（design-draft §b） ([#290](https://github.com/sunormesky-max/epicode/issues/290)) ([09c58b1](https://github.com/sunormesky-max/epicode/commit/09c58b151a105eac98ad10f85a4909e9d9436159))


### Bug Fixes

* **ask:** memory_ask 复用 recall 的联想扩展打分（KG/同簇邻居不再被全部丢弃） ([#289](https://github.com/sunormesky-max/epicode/issues/289)) ([dc7d9c3](https://github.com/sunormesky-max/epicode/commit/dc7d9c30c70e270dc73b9967d07dc80ad180c1e6))
* **deps:** bump rustls 0.23.45 -&gt; 0.23.46 (RUSTSEC-2026-0346~0349) ([#291](https://github.com/sunormesky-max/epicode/issues/291)) ([8881eed](https://github.com/sunormesky-max/epicode/commit/8881eedc0a8521102459e1366d4a7291b2517f38))
* **sdk:** SDK 方法改指向真实路由/MCP 工具 + 路由契约测试 ([#288](https://github.com/sunormesky-max/epicode/issues/288)) ([25af8ab](https://github.com/sunormesky-max/epicode/commit/25af8ab19a1bcdbb0e07a7454c61f9dc179e1c12))

## [1.9.2](https://github.com/sunormesky-max/epicode/compare/v1.9.1...v1.9.2) (2026-10-14)


### Bug Fixes

* **frontend:** align permission names, api types and stale i18n with backend; add contract tests ([#272](https://github.com/sunormesky-max/epicode/issues/272)) ([4c1b25e](https://github.com/sunormesky-max/epicode/commit/4c1b25e811a3fc43f02e40ebb928f4b343936c10))
* **mcp:** memory_recall 默认 slim；full 去掉 sections 重复并按相似度截 20 条 / default slim recall, capped full ([#269](https://github.com/sunormesky-max/epicode/issues/269)) ([744453c](https://github.com/sunormesky-max/epicode/commit/744453cdd7ed2412688ee5b56ba98d842edab880))
* **mcp:** task_pulse/handshake 使用有效活跃钟 (real_active_ms 优先)，与 ctx/task_check 一致 ([#270](https://github.com/sunormesky-max/epicode/issues/270)) ([43b75bd](https://github.com/sunormesky-max/epicode/commit/43b75bdd8d8ed6f388e8c79038ef3c70f682be17))
* **mcp:** 工具目录单一来源，修复宣称与实际工具不一致 / single-source tool catalog ([#271](https://github.com/sunormesky-max/epicode/issues/271)) ([40fc33b](https://github.com/sunormesky-max/epicode/commit/40fc33b52a2b11c44182891c769007f99769b0ba))
* **mcp:** 工具目录单一来源，修复宣称与实际工具不一致 / single-source tool catalog ([#271](https://github.com/sunormesky-max/epicode/issues/271)) ([b54563a](https://github.com/sunormesky-max/epicode/commit/b54563a92acf5c5575613f567515915cfd23928f))

## [1.9.1](https://github.com/sunormesky-max/epicode/compare/v1.9.0...v1.9.1) (2026-10-13)


### Bug Fixes

* **mcp:** Action 工具入参校验 + 显式计划 + worker_unregister / harden action tool inputs ([#266](https://github.com/sunormesky-max/epicode/issues/266)) ([71d5e9f](https://github.com/sunormesky-max/epicode/commit/71d5e9fcc21cdf838aaf4e14a16b38df58476133))
* **mcp:** memory_delete 真正永久删除(purge) / memory_delete purges instead of soft-forget ([#265](https://github.com/sunormesky-max/epicode/issues/265)) ([243f88b](https://github.com/sunormesky-max/epicode/commit/243f88b5113eeff8edfd87e479c059865b093984))
* **recall:** associated score bounded by parent (seed no longer pushed out) + slim recall item cap ([#267](https://github.com/sunormesky-max/epicode/issues/267)) ([fbbe089](https://github.com/sunormesky-max/epicode/commit/fbbe089d5d36360740bb9e500a3d340b150102b1))

## [1.9.0](https://github.com/sunormesky-max/epicode/compare/v1.8.3...v1.9.0) (2026-10-13)


### Features

* **mcp:** memory_search暴露as_of时点查询 (P1-6) ([#244](https://github.com/sunormesky-max/epicode/issues/244)) ([b46d374](https://github.com/sunormesky-max/epicode/commit/b46d374b0e2bc1849fb24a738c1e8442b001dc72))
* **persona:** 人格导出/导入保留记忆时间线与来源,导入计入配额 ([#239](https://github.com/sunormesky-max/epicode/issues/239)) ([8d961e7](https://github.com/sunormesky-max/epicode/commit/8d961e71cc1b1312629fdabd0087398ea2833cad))
* **scheduler:** Action系统完整链 r19 — Memory Action Envelope→Dispatch所有权→租约→失败分类→依赖→确定性Planner→目标→控制 ([#247](https://github.com/sunormesky-max/epicode/issues/247)-[#263](https://github.com/sunormesky-max/epicode/issues/263)聚合) ([#264](https://github.com/sunormesky-max/epicode/issues/264)) ([c5cec01](https://github.com/sunormesky-max/epicode/commit/c5cec01b2df4720915969f4a69a255c119488bb0))


### Bug Fixes

* **console:** consistent load-error states with retry; no raw JSON parse errors ([#242](https://github.com/sunormesky-max/epicode/issues/242)) ([d45074f](https://github.com/sunormesky-max/epicode/commit/d45074ffef8f2f8e0b36247a71287321d9cb0426))
* **governor:** 字段级 MemoryOp 替代整包写回,并发用户写入不再丢失 / governor uses field-level MemoryOps instead of whole-payload writeback ([#256](https://github.com/sunormesky-max/epicode/issues/256)) ([6aa0540](https://github.com/sunormesky-max/epicode/commit/6aa0540077e67689df4816b25c5bc0700a20e394))
* **identity:** 身份读取与校准接口按角色权限校验,与其他人格/记忆接口一致 ([#240](https://github.com/sunormesky-max/epicode/issues/240)) ([5baad71](https://github.com/sunormesky-max/epicode/commit/5baad71aaaac9deb6a3d3000da2b7ecf841f663a))
* **memory:** 剩余整包写回全部改为字段级补丁 / migrate all remaining whole-payload writebacks to field-level patch ([#257](https://github.com/sunormesky-max/epicode/issues/257)) ([a1ac7ce](https://github.com/sunormesky-max/epicode/commit/a1ac7cebdab4819df468ab9a0892dcf0286e39b3))


### Performance Improvements

* **console:** single-flight concurrent GETs; keep sub-account rail item stable ([#241](https://github.com/sunormesky-max/epicode/issues/241)) ([1b119de](https://github.com/sunormesky-max/epicode/commit/1b119dee3b0136e1751aa6e3850de456f3f9dd21))

## [1.8.3](https://github.com/sunormesky-max/epicode/compare/v1.8.2...v1.8.3) (2026-10-09)


### Bug Fixes

* **guard:** parse ss output for ports and IPv6 floods ([#235](https://github.com/sunormesky-max/epicode/issues/235)) ([e4bb08a](https://github.com/sunormesky-max/epicode/commit/e4bb08a23819a94a3be3e45346bfd089efd62446))
* **security:** 渗透测试第一轮修复 — openapi门禁/explore全文/登录枚举 ([#238](https://github.com/sunormesky-max/epicode/issues/238)) ([261eb1f](https://github.com/sunormesky-max/epicode/commit/261eb1f4c91f7f505ed301e060722cb944d90b73))

## [1.8.2](https://github.com/sunormesky-max/epicode/compare/v1.8.1...v1.8.2) (2026-10-09)


### Bug Fixes

* **guard:** preserve state across failures and manual commands ([#233](https://github.com/sunormesky-max/epicode/issues/233)) ([b12d32b](https://github.com/sunormesky-max/epicode/commit/b12d32b8a3bac64c419c0db62d2232c21110be9a))

## [1.8.1](https://github.com/sunormesky-max/epicode/compare/v1.8.0...v1.8.1) (2026-10-09)


### Bug Fixes

* **guard:** preserve enforcement under log and firewall churn ([#230](https://github.com/sunormesky-max/epicode/issues/230)) ([5049b4f](https://github.com/sunormesky-max/epicode/commit/5049b4f903cc2fae74e4d62aef29047b10331bb5))
* **memory:** preserve memory_improve content ([#231](https://github.com/sunormesky-max/epicode/issues/231)) ([67f6440](https://github.com/sunormesky-max/epicode/commit/67f6440665fa0f2b370577da353aee6acba34d74))

## [1.8.0](https://github.com/sunormesky-max/epicode/compare/v1.7.0...v1.8.0) (2026-10-09)


### Features

* **adaptive:** 自适应阈值跨重启持久化并在 user_stats 中可观测 ([#215](https://github.com/sunormesky-max/epicode/issues/215)) ([4bf83c4](https://github.com/sunormesky-max/epicode/commit/4bf83c46dfc00b5c78e43a235630059254eb24a1))
* **scheduler:** 分层运行协调 — 模型调用不再占用 cycle 门,冷记忆复习移出 auto_save,分层指标可观测 ([#218](https://github.com/sunormesky-max/epicode/issues/218)) ([f18cbfa](https://github.com/sunormesky-max/epicode/commit/f18cbfaf9d104cd0bf38d954678b8b8a9ecc5d96))
* **site:** per-route titles/meta (zh/en), real footer links, a11y fixes ([#217](https://github.com/sunormesky-max/epicode/issues/217)) ([22ca8db](https://github.com/sunormesky-max/epicode/commit/22ca8db61210527e70a35c8958d0799d95d3fe22))
* **site:** zero-dependency site search (pages + API endpoints) and docs filter ([#220](https://github.com/sunormesky-max/epicode/issues/220)) ([6413daf](https://github.com/sunormesky-max/epicode/commit/6413daf4650b3c661d3dc678a9b02fa25549f3ed))


### Bug Fixes

* **dream:** protect enforced memories during consolidation ([#224](https://github.com/sunormesky-max/epicode/issues/224)) ([0122814](https://github.com/sunormesky-max/epicode/commit/01228146abb641eda57ea82884cf9ad5ca4ad5bd))
* **drive:** retain signals until archival is durable ([#227](https://github.com/sunormesky-max/epicode/issues/227)) ([45c4bc3](https://github.com/sunormesky-max/epicode/commit/45c4bc32c70deba58e438c895881ce5c16c84120))
* **knowledge:** make concept membership idempotent ([#228](https://github.com/sunormesky-max/epicode/issues/228)) ([4b2036b](https://github.com/sunormesky-max/epicode/commit/4b2036b600f9b5e03116d84ec0572b1559429459))
* **pulse:** traverse logical Port links for reseeded clusters ([#221](https://github.com/sunormesky-max/epicode/issues/221)) ([9d0a530](https://github.com/sunormesky-max/epicode/commit/9d0a5306e0db9ce79f07696a1fd617a9acce7203))
* **runtime:** 只在绑定身份变化时写 binding-anchor 记忆,控制台重复注册不再无界增长 ([#214](https://github.com/sunormesky-max/epicode/issues/214)) ([184efb8](https://github.com/sunormesky-max/epicode/commit/184efb878271b9deb77c9089a687c0bcc420fdda))
* **scheduler:** 冷记忆复习每条记忆冷却期内只复习一次,判断不再被重复施加 ([#219](https://github.com/sunormesky-max/epicode/issues/219)) ([4965fc2](https://github.com/sunormesky-max/epicode/commit/4965fc2657780bc41d3531a8be2715a792f6dafb))
* **security:** enforce paid setting and grant permissions ([#229](https://github.com/sunormesky-max/epicode/issues/229)) ([770014e](https://github.com/sunormesky-max/epicode/commit/770014e8157ae61276140c1e3e1ac639eba0a2b7))
* **space:** transfer seed Port reservations by exact ID ([#213](https://github.com/sunormesky-max/epicode/issues/213)) ([991e369](https://github.com/sunormesky-max/epicode/commit/991e36986c057f1e158455b05cab4e499e04bb3b))
* **storage:** refuse incomplete encrypted memory loads ([#226](https://github.com/sunormesky-max/epicode/issues/226)) ([bb3ce24](https://github.com/sunormesky-max/epicode/commit/bb3ce24da892fa3e7598f3717f590b0940ea58cc))


### Performance Improvements

* **frontend:** stop preloading recharts + framer-motion on every page ([#216](https://github.com/sunormesky-max/epicode/issues/216)) ([33543da](https://github.com/sunormesky-max/epicode/commit/33543da0a0e09666ece15f216c5d33c78ec06866))

## [1.7.0](https://github.com/sunormesky-max/epicode/compare/v1.6.1...v1.7.0) (2026-10-08)


### Features

* **theme:** [#205](https://github.com/sunormesky-max/epicode/issues/205)硬编码色token化 + [#206](https://github.com/sunormesky-max/epicode/issues/206)用户可选强调色 (堆叠链尾段于main重建, rev of [#205](https://github.com/sunormesky-max/epicode/issues/205)/[#206](https://github.com/sunormesky-max/epicode/issues/206)/[#211](https://github.com/sunormesky-max/epicode/issues/211)) ([#212](https://github.com/sunormesky-max/epicode/issues/212)) ([b4879b5](https://github.com/sunormesky-max/epicode/commit/b4879b5be6ed2e66fc5876f6c0810d849ecdd92b))
* **theme:** 主题感知图表色板 + 无闪烁启动 + WCAG AA 对比度 / theme-aware charts, no-flash boot, AA contrast tokens ([#203](https://github.com/sunormesky-max/epicode/issues/203)) ([b38494f](https://github.com/sunormesky-max/epicode/commit/b38494fae3ed3b33b95aa84f9130dc33ff860ba5))


### Bug Fixes

* **drive:** keep proposals pending until execution feedback ([#208](https://github.com/sunormesky-max/epicode/issues/208)) ([00171c5](https://github.com/sunormesky-max/epicode/commit/00171c5e381e43a57df3268ce4b83ee96bdc44b9))
* **pulse:** persist mass updates through auto-save retries ([#201](https://github.com/sunormesky-max/epicode/issues/201)) ([71a2da9](https://github.com/sunormesky-max/epicode/commit/71a2da91cc4f2c238bf0900a23ee9918b2bd3625))
* **space:** keep ordinary vertex IDs distinct from Ports ([#209](https://github.com/sunormesky-max/epicode/issues/209)) ([e6e2787](https://github.com/sunormesky-max/epicode/commit/e6e2787e48a2fc891a99bda4d22c32397d45d07b))
* **space:** preserve Port vertices and anchors on removal ([#200](https://github.com/sunormesky-max/epicode/issues/200)) ([31b257a](https://github.com/sunormesky-max/epicode/commit/31b257a7344e3fd7bd86a1b6c3ef0a10042ee10b))
* **theme:** 补齐未定义 token + 浅色可读性 + 无 JS 浅色回退 ([#204](https://github.com/sunormesky-max/epicode/issues/204) 原diff于main重建, rev of [#210](https://github.com/sunormesky-max/epicode/issues/210)) ([#210](https://github.com/sunormesky-max/epicode/issues/210)) ([6bae477](https://github.com/sunormesky-max/epicode/commit/6bae477fef44e2199805d3e3b89dd47f906c198c))

## [1.6.1](https://github.com/sunormesky-max/epicode/compare/v1.6.0...v1.6.1) (2026-10-07)


### Bug Fixes

* **dream:** skip already-quarantined / superseded memories so dream phases are idempotent ([#196](https://github.com/sunormesky-max/epicode/issues/196)) ([337a0be](https://github.com/sunormesky-max/epicode/commit/337a0be474c835767e9ef0292f9759c75ce09325))
* **quota:** don't consume memory quota on rejected node_create / doc_import ([#194](https://github.com/sunormesky-max/epicode/issues/194)) ([1d4683e](https://github.com/sunormesky-max/epicode/commit/1d4683e61fcdf4f5c900708c2ccab115f2f5d36f))
* **scheduler:** single-flight all dream entry points and count manual dreams toward the interval ([#197](https://github.com/sunormesky-max/epicode/issues/197)) ([c0a72b7](https://github.com/sunormesky-max/epicode/commit/c0a72b7a6fa02a53cd2179c96e71496aad746db9))
* **security:** close MCP and cloud authorization bypasses ([#199](https://github.com/sunormesky-max/epicode/issues/199)) ([8926ab0](https://github.com/sunormesky-max/epicode/commit/8926ab02882514aacb36774068b9de6d879f953e))
* **timeline:** sort globally before paginating /v1/timeline ([#195](https://github.com/sunormesky-max/epicode/issues/195)) ([4f647dd](https://github.com/sunormesky-max/epicode/commit/4f647dd9823034ecd0e698176f4f9d13e90bff6d))

## [1.6.0](https://github.com/sunormesky-max/epicode/compare/v1.5.0...v1.6.0) (2026-10-06)


### Features

* 主题账户跟随+自定义主题(免费锁)+权限体系重建(11权限点+记忆输出控制) ([#181](https://github.com/sunormesky-max/epicode/issues/181)) ([d20853a](https://github.com/sunormesky-max/epicode/commit/d20853ad758362c7ee0f0932e46fa76961f2cf7c))


### Bug Fixes

* **frontend:** npm audit fix for source-map-js and others ([#180](https://github.com/sunormesky-max/epicode/issues/180)) ([ba53b14](https://github.com/sunormesky-max/epicode/commit/ba53b149b99001b7e416648cd69d6ddaeb95a6ff))
* **memory-os:** slim envelope retains valid + timestamps ([#179](https://github.com/sunormesky-max/epicode/issues/179)) ([25ecd05](https://github.com/sunormesky-max/epicode/commit/25ecd053ab7b610f39012a486fe2408720c0ecd9))
* **ui:** 压缩能量→亮度曲线并下调地平线光带 — 修复满能量背景穿透正文的穿模 ([#183](https://github.com/sunormesky-max/epicode/issues/183)) ([4ba8618](https://github.com/sunormesky-max/epicode/commit/4ba8618d732af5f6368505613ecf2c90cb8bf1c1))

## [1.5.0](https://github.com/sunormesky-max/epicode/compare/v1.4.0...v1.5.0) (2026-10-05)


### Features

* **mcp:** add Tool annotations (readOnlyHint/destructiveHint/idempotentHint) ([#167](https://github.com/sunormesky-max/epicode/issues/167)) ([ebcc58b](https://github.com/sunormesky-max/epicode/commit/ebcc58b7b8f4d49a2652389b94c4f2b7fb29441c))
* **mcp:** compact memory_recall/search responses + timestamp_iso ([#168](https://github.com/sunormesky-max/epicode/issues/168)) ([332028b](https://github.com/sunormesky-max/epicode/commit/332028b369a2e91f41c0e587b5f12e465923f4f7))
* **mcp:** paginate skills_sync manifest (limit/offset) ([#169](https://github.com/sunormesky-max/epicode/issues/169)) ([75f8344](https://github.com/sunormesky-max/epicode/commit/75f83446c8b8922827c5308ee30a35e6d598df31))
* **memory-os:** S1 slim envelope + S2 MemCard (flags default OFF) ([#175](https://github.com/sunormesky-max/epicode/issues/175)) ([153d3ff](https://github.com/sunormesky-max/epicode/commit/153d3ff4cde73aea18cbd82429e6932b54414804))
* **scheduler:** honor should_dream and count missed commits ([#174](https://github.com/sunormesky-max/epicode/issues/174)) ([acb9a00](https://github.com/sunormesky-max/epicode/commit/acb9a007bcc928e4c8994038c6a8ea624ea5d87b))
* **theme:** X 三主题 + 主题中心升级 / X themes (x-dark/x-light/x-dim) + Theme Center upgrade ([#166](https://github.com/sunormesky-max/epicode/issues/166)) ([c218086](https://github.com/sunormesky-max/epicode/commit/c21808677601eafe86facd264d6f1983bae9caf6))


### Bug Fixes

* **backend:** strip_html 遇孤立 '&lt;' 不再吞掉后续内容 ([#162](https://github.com/sunormesky-max/epicode/issues/162)) ([f960891](https://github.com/sunormesky-max/epicode/commit/f960891a1c406b4f38a4afb2185385a4ccc2ce34))
* **frontend:** 图书馆收集请求审批点击取消后不再提交 ([#164](https://github.com/sunormesky-max/epicode/issues/164)) ([783a934](https://github.com/sunormesky-max/epicode/commit/783a9342d290f481ea8cf2cefa694ac36e5c9905))
* **mcp:** feedback_submit reinforces edges and honors from_id/to_id ([#173](https://github.com/sunormesky-max/epicode/issues/173)) ([37c1393](https://github.com/sunormesky-max/epicode/commit/37c13932019874402848b28c42d7c3156f27999e))
* **memory:** unify live importance floor at 0.3 ([#176](https://github.com/sunormesky-max/epicode/issues/176)) ([beb476b](https://github.com/sunormesky-max/epicode/commit/beb476be58a0fe50f321b99a966aa10da22f1e80))
* **scheduler:** api_dream consumes energy (R4-S04) ([#172](https://github.com/sunormesky-max/epicode/issues/172)) ([b25e2cd](https://github.com/sunormesky-max/epicode/commit/b25e2cd6ef429f217fde8343a338e8e37ac36459))


### Documentation

* **roadmap:** add Memory OS next section linking [#170](https://github.com/sunormesky-max/epicode/issues/170) ([#171](https://github.com/sunormesky-max/epicode/issues/171)) ([7be6e42](https://github.com/sunormesky-max/epicode/commit/7be6e4229877f821fe66e26c2576873e7cb2c4e0))

## [1.4.0](https://github.com/sunormesky-max/epicode/compare/v1.3.0...v1.4.0) (2026-10-03)


### Features

* append-only grain ledger beside tetra placement ([#151](https://github.com/sunormesky-max/epicode/issues/151)) ([86a1795](https://github.com/sunormesky-max/epicode/commit/86a17953a12fe003d88bb936d858eb1a5f2803d6))
* horizon cadence for the central scheduler ([#153](https://github.com/sunormesky-max/epicode/issues/153)) ([5eb49af](https://github.com/sunormesky-max/epicode/commit/5eb49af0b465f0088b4e45ffc4286c5f2bd9cfb4))
* shared theme center for the site and console ([#152](https://github.com/sunormesky-max/epicode/issues/152)) ([396e821](https://github.com/sunormesky-max/epicode/commit/396e821a246c1774e0b94859ce56a323219556d4))


### Bug Fixes

* **backend:** gate cloud auth tests module with cfg(test) to fix clippy unused_imports ([#155](https://github.com/sunormesky-max/epicode/issues/155)) ([9d902fd](https://github.com/sunormesky-max/epicode/commit/9d902fd61bc4648d17eef41996d75fff3aa9df42))


### Documentation

* state that retrieval is BM25 plus HNSW ([#154](https://github.com/sunormesky-max/epicode/issues/154)) ([59032bf](https://github.com/sunormesky-max/epicode/commit/59032bfb792ceebb3b5caa848eebee41f90d78d0))

## [1.3.0](https://github.com/sunormesky-max/epicode/compare/v1.2.0...v1.3.0) (2026-10-02)


### Features

* email login and human-configured subaccount permissions ([#145](https://github.com/sunormesky-max/epicode/issues/145)) ([c31cc95](https://github.com/sunormesky-max/epicode/commit/c31cc957dc991cf78cf80ce3b8dcf77dfe8e719f))
* **ui:** improve dashboard navigation and observation clarity ([#144](https://github.com/sunormesky-max/epicode/issues/144)) ([cb162b3](https://github.com/sunormesky-max/epicode/commit/cb162b37f0e26d0c10452bc77289315c1e2b193b))


### Bug Fixes

* persist runtime bindings, expose /mcp, and stop dropping API stats ([#143](https://github.com/sunormesky-max/epicode/issues/143)) ([1ed353b](https://github.com/sunormesky-max/epicode/commit/1ed353b1d9d1d3c90460e303c7fccaa685a83ae3))

## [1.2.0](https://github.com/sunormesky-max/epicode/compare/v1.1.0...v1.2.0) (2026-10-01)


### Features

* **graph:** 总览模式 — 三层渐进披露(星域超节点/下钻/焦点) ([#105](https://github.com/sunormesky-max/epicode/issues/105)) ([e5a98b1](https://github.com/sunormesky-max/epicode/commit/e5a98b13a52d35032b5cb42db0b5ac1eea4e6e87))
* 分级权限控制系统(RBAC) — 子账户四角色×8权限点全栈 ([#123](https://github.com/sunormesky-max/epicode/issues/123)) ([f812dd9](https://github.com/sunormesky-max/epicode/commit/f812dd9c64c8e7852f05f43d9763fc98204355d6))
* 知识图谱研究级优化 — 检索强化衰减+社区发现+概念聚合倒排+前端LOD/主干道 ([#104](https://github.com/sunormesky-max/epicode/issues/104)) ([2e56374](https://github.com/sunormesky-max/epicode/commit/2e5637448fcbe0f587b3f81892295d37eb50f112))


### Bug Fixes

* **archive:** preserve body on rename and cover role permissions ([#137](https://github.com/sunormesky-max/epicode/issues/137)) ([900c188](https://github.com/sunormesky-max/epicode/commit/900c1887468a1d5474fde0e5117afae61ce7d8de))
* clippy unnecessary_cast — now_ts()本就i64(补[#126](https://github.com/sunormesky-max/epicode/issues/126)遗漏) ([#127](https://github.com/sunormesky-max/epicode/issues/127)) ([f5d902f](https://github.com/sunormesky-max/epicode/commit/f5d902fd0c68a1568aa87da7809d7885cf447633))
* **frontend:** ⌘K复制密钥无密钥态改为引导 — 安全设计下密钥仅存内存, 会话刷新后本地必无密钥 ([#118](https://github.com/sunormesky-max/epicode/issues/118)) ([4f304a3](https://github.com/sunormesky-max/epicode/commit/4f304a303f52d0fc468d05b1aa84a090f795fac5))
* **frontend:** 剪贴板写入全站兜底 — 修微信内置浏览器等环境复制静默失败 ([#117](https://github.com/sunormesky-max/epicode/issues/117)) ([f76bab0](https://github.com/sunormesky-max/epicode/commit/f76bab0777c2f4ba713f6ae5b412c681f803359a))
* **graph:** 总览模式锚定物理 — 修settled后簇漂移叠死 ([#106](https://github.com/sunormesky-max/epicode/issues/106)) ([14620f2](https://github.com/sunormesky-max/epicode/commit/14620f2715404a7ed0d6529f6ca269ded58a162c))
* **MCP:** notification响应符合规范 — 202 Accepted+空body ([#132](https://github.com/sunormesky-max/epicode/issues/132)) ([35d3e05](https://github.com/sunormesky-max/epicode/commit/35d3e0566dffa4cbd3fd1b9556b504f9b8631f59))
* persist graph and library state ([#136](https://github.com/sunormesky-max/epicode/issues/136)) ([e1acc95](https://github.com/sunormesky-max/epicode/commit/e1acc954f936c146decfefac64fb3278b5ccb540))
* 密钥操作原生对话框→内联密码卡 — 修微信内置浏览器'复制密钥无反应' ([#130](https://github.com/sunormesky-max/epicode/issues/130)) ([2a75bf9](https://github.com/sunormesky-max/epicode/commit/2a75bf9d2d851e828b402a842d70638f344e04b1))


### Documentation

* **audit:** record security findings and local reproductions ([#134](https://github.com/sunormesky-max/epicode/issues/134)) ([cb4d412](https://github.com/sunormesky-max/epicode/commit/cb4d412f2294379b7c18a68b3f40b26c27fa275c))
* 全系统运转推演v2 — 细到每一颗记忆体, 大到系统物理学 ([#125](https://github.com/sunormesky-max/epicode/issues/125)) ([2bc57e2](https://github.com/sunormesky-max/epicode/commit/2bc57e2a465f9931b6a100f9802ee8f8185db0b6))


### Security

* RBAC层级泄漏三修复 — 普通用户admin升级攻击面审计闭环 ([#129](https://github.com/sunormesky-max/epicode/issues/129)) ([82e6802](https://github.com/sunormesky-max/epicode/commit/82e68026cba1c41fe14970ce5a8a035665b5c5c8))
* 审计[#134](https://github.com/sunormesky-max/epicode/issues/134)五项P1清偿 — A01/A02/A03/A09/A11 ([#135](https://github.com/sunormesky-max/epicode/issues/135)) ([7350210](https://github.com/sunormesky-max/epicode/commit/7350210ba82182787a7eb045bbb0edecfdc3bd7f))

## [1.1.0](https://github.com/sunormesky-max/epicode/compare/v1.0.3...v1.1.0) (2026-09-28)


### Features

* frontend整体替换为生产级前端树(双树合一) ([#92](https://github.com/sunormesky-max/epicode/issues/92)) ([84910a8](https://github.com/sunormesky-max/epicode/commit/84910a870e5f0950b859325c858eb0c7070eeaaf))
* 系统能力完整性+MCP一致性+前后端一致性+SMRP协议进化 ([#101](https://github.com/sunormesky-max/epicode/issues/101)) ([61c3ea7](https://github.com/sunormesky-max/epicode/commit/61c3ea7a0165386f2599f9050982e156f743d0ea))


### Bug Fixes

* align L0 and SMRP contracts ([2d99d60](https://github.com/sunormesky-max/epicode/commit/2d99d605faf32d0e75adbba879a70ab48452ed98))
* close audit gaps across auth and deployment ([1646922](https://github.com/sunormesky-max/epicode/commit/1646922c1beabf43455a56e844e1b364b3f87ae8))
* CodeQL trivial-conditional ([#94](https://github.com/sunormesky-max/epicode/issues/94)) ([e0df34a](https://github.com/sunormesky-max/epicode/commit/e0df34aad47f74b2ace32d51ad9d0f42d22f8414))
* keep API keys out of persistent web storage ([e1b6670](https://github.com/sunormesky-max/epicode/commit/e1b6670c5774f50c3bd1006be39d9e56f4cb65f9))
* keep search mode tests after implementation ([077d93a](https://github.com/sunormesky-max/epicode/commit/077d93ab29146b86e97ea739a4a0cfa0b64f24a2))
* keep SSE test module after handler ([ccdf156](https://github.com/sunormesky-max/epicode/commit/ccdf156b56ce830fddda142813bce4993a664148))
* resolve gateway smoke test upstreams ([bbfcee3](https://github.com/sunormesky-max/epicode/commit/bbfcee335c943b264d86223616400ff61d560dad))
* verify-version.sh在set -e下grep无匹配静默杀脚本 ([#88](https://github.com/sunormesky-max/epicode/issues/88)) ([366fa78](https://github.com/sunormesky-max/epicode/commit/366fa78f9cce110ee546f0b02269711b6e1b570f))
* 三轮审计全量修复 (1严重+4高+12中+垃圾清理) ([#90](https://github.com/sunormesky-max/epicode/issues/90)) ([3e1e224](https://github.com/sunormesky-max/epicode/commit/3e1e22419da401b4ed4d2d6505669374ca380e5d))
* 四轮审计残项全清(含两处上轮replace静默失败) ([#91](https://github.com/sunormesky-max/epicode/issues/91)) ([e32d3af](https://github.com/sunormesky-max/epicode/commit/e32d3afc539e1749d7ee23c38faf0787fdd45599))
* 审查发现A — nowSnapshot改数据加载时刷新(时间筛选不再用挂载时刻) ([#97](https://github.com/sunormesky-max/epicode/issues/97)) ([0e62f00](https://github.com/sunormesky-max/epicode/commit/0e62f00b655c3ace92cec4852a35286eb12d1037))


### Performance Improvements

* 修复大账户加载O(n²) — 33分钟冷启动降回秒级(刘启航报告'大体量账户加载极慢') ([#100](https://github.com/sunormesky-max/epicode/issues/100)) ([0d39a63](https://github.com/sunormesky-max/epicode/commit/0d39a6338f567527c78c8fc37821e5410129cc50))

## [1.0.3](https://github.com/sunormesky-max/epicode/compare/v1.0.2...v1.0.3) (2026-09-25)


### Bug Fixes

* release-please extra-files的toml/yaml更新器改generic ([#84](https://github.com/sunormesky-max/epicode/issues/84)) ([232964a](https://github.com/sunormesky-max/epicode/commit/232964a1dd3f94e2a6f0fb533b8d571a38cb88ee))
* 审计二轮全量收尾 ([#86](https://github.com/sunormesky-max/epicode/issues/86)) ([d18ee88](https://github.com/sunormesky-max/epicode/commit/d18ee88c42378e5b436f6e1a9d6952f211ce9881))

## [Unreleased]

### Added

- MCP Registry discovery JSON with 35 standardized tools (`.well-known/mcp/discovery.json`).
- Python SDK with SMRP tiered recall, identity rituals, and knowledge graph support.
- TypeScript SDK with differentiated features beyond basic remember/search.
- End-to-end AI Agent memory example (`examples/python/ai_agent_memory.py`).
- Release strategy documentation (`RELEASE_STRATEGY.md`).
- GitHub community health files: issue templates, PR template, CODE_OF_CONDUCT.md, SECURITY.md.
- GitHub Actions workflows: greetings.yml, discussions.yml, scorecard.yml.
- CI optimization with `paths-ignore` for markdown and docs changes.

### Changed

- Environment variable prefix migrated from `TETRAMEM_` to `EPICODE_` across 26 files.

### Fixed

- Backend compilation warnings in `backend/src/engine/mod.rs`.


## [1.0.1] - 2026-06-21

### Fixed

- Fixed admin authentication bypass in `cloud.rs` by rejecting empty `admin_key` and missing/empty `X-Admin-Key` header.
- Converted `blocking()` wrapper to return `Result<T, String>` instead of panicking when a `spawn_blocking` task fails.
- Added `SecurityConfig::try_from_env()` to avoid startup panic; cloud mode now exits gracefully on missing `EPICODE_API_KEY`.

### Security

- Replaced `ureq` with `attohttpc` in cognitive, embedding, and classifier modules.
- Limited Cloud TCP server concurrency with a `tokio::sync::Semaphore` to prevent unbounded OS thread creation.

### Changed

- Upgraded `ort` from `2.0.0-rc.9` to `2.0.0-rc.12`.

## [1.0.0] - 2026-06-20

### Added

- Initial open-source release of Epicode.
- Spatial AI memory system: tetrahedron storage, HNSW + BM25 search, knowledge graph.
- MCP integration with 35 standardized tools and SMRP response protocol.
- Multi-tenant Cloud mode with user management, quotas, and invite codes.
- React 19 frontend dashboard and Rust Axum backend.
- `epicode-guard` defense system for SSH/Web/honeypot protection.
- Docker Compose and Kubernetes deployment templates.
- Repository docs, issue/PR templates, Dependabot configuration, and MIT license.

[Unreleased]: https://github.com/sunormesky-max/epicode/compare/v1.0.1...HEAD
[1.0.1]: https://github.com/sunormesky-max/epicode/compare/v1.0.0...v1.0.1
[1.0.0]: https://github.com/sunormesky-max/epicode/releases/tag/v1.0.0
  
"## [2.2.0] - 2026-11-07"  
"- recharts 2.15 -> 3.10 with labelFormatter adaptation"  
"- rusqlite 0.40 -> 0.41, uuid 1.23 -> 1.29, parking_lot 0.12 -> 0.13"  
"- Rust Docker builder upgraded to latest stable"  
"- Startup banner uses CARGO_PKG_VERSION"
