# Changelog

## [0.21.0](https://github.com/intigraph/tambo/compare/v0.20.6...v0.21.0) (2027-01-02)


### Features

* **runtime:** build and verify a Linux x86_64 job runtime ([#540](https://github.com/intigraph/tambo/issues/540)) ([f6dfb9f](https://github.com/intigraph/tambo/commit/f6dfb9fe19266d1ada3e94341601c12fa4fb9500))

## [0.20.6](https://github.com/intigraph/tambo/compare/v0.20.5...v0.20.6) (2027-01-01)


### Bug Fixes

* **brew:** keep track of reparented descendants on a slow host ([#538](https://github.com/intigraph/tambo/issues/538)) ([a1a1ca0](https://github.com/intigraph/tambo/commit/a1a1ca08a318ef5c421981ebf9b738d95e22441d))

## [0.20.5](https://github.com/intigraph/tambo/compare/v0.20.4...v0.20.5) (2027-01-01)


### Bug Fixes

* **builtins:** bump yupana to 0.29.3 (aegis-1i5h1j.5) ([#536](https://github.com/intigraph/tambo/issues/536)) ([3cb20b1](https://github.com/intigraph/tambo/commit/3cb20b13121c55b21452e33af117024871ec46b1))
* **members:** bump seeds to 0.54.1 (aegis-1i5h1j.5) ([#535](https://github.com/intigraph/tambo/issues/535)) ([ea8499f](https://github.com/intigraph/tambo/commit/ea8499fe65916f956ccd3b14c7a1bda8a77273e3))

## [0.20.4](https://github.com/intigraph/tambo/compare/v0.20.3...v0.20.4) (2026-12-31)


### Bug Fixes

* **doctor:** judge Yupana hooks per item from the st hook check ([#470](https://github.com/intigraph/tambo/issues/470)) ([d44c47e](https://github.com/intigraph/tambo/commit/d44c47edfd9fdd90f8ef7329e2c27089b8302a9a))
* **verify:** judge Yupana hook status when yupana exits 1 ([#534](https://github.com/intigraph/tambo/issues/534)) ([407e4af](https://github.com/intigraph/tambo/commit/407e4af9bf0fc3eec7a0a610419cee827b24504f))

## [0.20.3](https://github.com/intigraph/tambo/compare/v0.20.2...v0.20.3) (2026-12-31)


### Bug Fixes

* **builtins:** bump desire-path to 0.20.0 (aegis-1i5h1j.5) ([#530](https://github.com/intigraph/tambo/issues/530)) ([232a4c1](https://github.com/intigraph/tambo/commit/232a4c19aa0d44e78ce8d675dc9e5861c3361d8c))
* **builtins:** bump yupana to 0.29.2 (aegis-1i5h1j.5) ([#529](https://github.com/intigraph/tambo/issues/529)) ([1284b79](https://github.com/intigraph/tambo/commit/1284b799d82207d1ac7bc8dd6a6d9e0d3e842986))
* **members:** bump seeds to 0.51.4 ([73d8282](https://github.com/intigraph/tambo/commit/73d8282470161e62e68cf53f2cfa008f557ca32e))
* **members:** bump seeds to 0.51.4 (aegis-1i5h1j.5) ([85c5826](https://github.com/intigraph/tambo/commit/85c582617c1cfbe1f5a6f3292e1918299cf331aa))

## [0.20.2](https://github.com/intigraph/tambo/compare/v0.20.1...v0.20.2) (2026-12-30)


### Bug Fixes

* **crew-seeds:** refuse endpoints with a port but no host ([#508](https://github.com/intigraph/tambo/issues/508)) ([7d76c26](https://github.com/intigraph/tambo/commit/7d76c261d5706f2763dda628df4ebdf3942a73d8))
* **crew:** decline setup when st reports no version of its own ([#517](https://github.com/intigraph/tambo/issues/517)) ([df12fd1](https://github.com/intigraph/tambo/commit/df12fd10f3bcaefe32850e98540e52c6a13cbbc5))
* **crew:** distinguish empty tmux listings from failed probes ([#523](https://github.com/intigraph/tambo/issues/523)) ([67b0f7d](https://github.com/intigraph/tambo/commit/67b0f7d5e5eae81b505ea02b4c1bfbd90b5d7282))
* **quipu:** prepare the default model and check fresh search readiness ([#522](https://github.com/intigraph/tambo/issues/522)) ([0e25ef5](https://github.com/intigraph/tambo/commit/0e25ef58e94a9b7e788343d1f1a5e8830b402f48))

## [0.20.1](https://github.com/intigraph/tambo/compare/v0.20.0...v0.20.1) (2026-12-30)


### Bug Fixes

* **crew:** persist Seeds settings with managed socket installs ([#477](https://github.com/intigraph/tambo/issues/477)) ([0ff39f2](https://github.com/intigraph/tambo/commit/0ff39f29d378ac152aceabd6629851c69a8aab09))

## [0.20.0](https://github.com/intigraph/tambo/compare/v0.19.26...v0.20.0) (2026-12-29)


### Features

* **crew:** configure Seeds boards and initialize isolated local projects ([#474](https://github.com/intigraph/tambo/issues/474)) ([c5228ba](https://github.com/intigraph/tambo/commit/c5228ba7c62875711acb50da2c399c7bd1aea715))
* **crew:** persist explicit Shantytown socket selections and verify configuration ([6fe5cb2](https://github.com/intigraph/tambo/commit/6fe5cb2dc7fe37799077c36daf24ed2f03517504))
* **crew:** persist explicit Shantytown sockets for reconnect ([d013478](https://github.com/intigraph/tambo/commit/d01347874a19410fb2f6a66e34e0600b01fc53a7))


### Bug Fixes

* **crew:** bind socket recovery to an existing verified store ([#476](https://github.com/intigraph/tambo/issues/476)) ([b201d14](https://github.com/intigraph/tambo/commit/b201d144542b8627a5f648090885d18d6623e33d))
* **crew:** validate socket plans before applying stack changes ([fac4a5c](https://github.com/intigraph/tambo/commit/fac4a5c0070c54a933bde10e2576ad9c8fb94760))

## [0.19.26](https://github.com/intigraph/tambo/compare/v0.19.25...v0.19.26) (2026-12-29)


### Bug Fixes

* **members:** bump seeds to 0.51.2 (aegis-1i5h1j.5) ([#471](https://github.com/intigraph/tambo/issues/471)) ([d0e083f](https://github.com/intigraph/tambo/commit/d0e083f63d7f40c7ed3bb540b86bc513816fe502))

## [0.19.25](https://github.com/intigraph/tambo/compare/v0.19.24...v0.19.25) (2026-12-28)


### Bug Fixes

* **audit:** retry transient HTTP 503s when checking published stack tables ([#468](https://github.com/intigraph/tambo/issues/468)) ([a0e2d0a](https://github.com/intigraph/tambo/commit/a0e2d0ae92f14107925b85b84940ff3e3cd4eb92))

## [0.19.24](https://github.com/intigraph/tambo/compare/v0.19.23...v0.19.24) (2026-12-28)


### Bug Fixes

* **builtins:** bump yupana to 0.29.1 (aegis-1i5h1j.5) ([#466](https://github.com/intigraph/tambo/issues/466)) ([6b58ca5](https://github.com/intigraph/tambo/commit/6b58ca59377e71213eb8032f634e960ad305864f))
* **members:** bump seeds to 0.51.1 (aegis-1i5h1j.5) ([#465](https://github.com/intigraph/tambo/issues/465)) ([321198f](https://github.com/intigraph/tambo/commit/321198fe189cbae7128230bdcf19859eeef49756))

## [0.19.23](https://github.com/intigraph/tambo/compare/v0.19.22...v0.19.23) (2026-12-27)


### Bug Fixes

* **builtins:** bump bobbin to 0.39.2 (aegis-1i5h1j.5) ([#460](https://github.com/intigraph/tambo/issues/460)) ([4011ab0](https://github.com/intigraph/tambo/commit/4011ab0993c49b2797a4841d5cb5fb780cfefc98))
* **builtins:** bump camayoc to 0.1.21 (aegis-1i5h1j.5) ([#463](https://github.com/intigraph/tambo/issues/463)) ([9316ed0](https://github.com/intigraph/tambo/commit/9316ed0987f8f34a0458c8ff99f7fb796817d932))
* **builtins:** bump desire-path to 0.19.2 (aegis-1i5h1j.5) ([#462](https://github.com/intigraph/tambo/issues/462)) ([e1135f6](https://github.com/intigraph/tambo/commit/e1135f6ed32bad874c41beb4cf205a7ae35dc7a4))
* **builtins:** bump yupana to 0.29.0 (aegis-1i5h1j.5) ([#461](https://github.com/intigraph/tambo/issues/461)) ([eda66b9](https://github.com/intigraph/tambo/commit/eda66b93964a0bba425ad702d170d66a8140c2ae))
* **members:** bump seeds to 0.51.0 (aegis-1i5h1j.5) ([#458](https://github.com/intigraph/tambo/issues/458)) ([03e2b84](https://github.com/intigraph/tambo/commit/03e2b84d9caf2de565fa7264fb6103e6c509c84c))
* **members:** bump shuttle to 0.13.7 (aegis-1i5h1j.5) ([#459](https://github.com/intigraph/tambo/issues/459)) ([3327819](https://github.com/intigraph/tambo/commit/332781954949fce7c235bb42cec79d93c92f8882))

## [0.19.22](https://github.com/intigraph/tambo/compare/v0.19.21...v0.19.22) (2026-12-26)


### Bug Fixes

* **knowledge:** document missing plan recovery and refresh the CLI source witness ([#457](https://github.com/intigraph/tambo/issues/457)) ([768c9d9](https://github.com/intigraph/tambo/commit/768c9d943e91ec7069458f5bb4f2a789706fe85f))
* **memory:** recover lost plans and report provisioning failures ([#455](https://github.com/intigraph/tambo/issues/455)) ([dddfa97](https://github.com/intigraph/tambo/commit/dddfa97c9d96e8dceff27ab9c024ad26452fb2c7))

## [0.19.21](https://github.com/intigraph/tambo/compare/v0.19.20...v0.19.21) (2026-12-26)


### Bug Fixes

* **guard:** accept configured Yupana hooks when st proves harness inactivity ([#452](https://github.com/intigraph/tambo/issues/452)) ([d966ce1](https://github.com/intigraph/tambo/commit/d966ce1adef7ee7c277d6e59abf8def04aa3f1dc))

## [0.19.20](https://github.com/intigraph/tambo/compare/v0.19.19...v0.19.20) (2026-12-26)


### Bug Fixes

* **builtins:** bump bobbin to 0.39.1 (aegis-1i5h1j.5) ([#444](https://github.com/intigraph/tambo/issues/444)) ([a768b37](https://github.com/intigraph/tambo/commit/a768b370d3dca0d200eabf2a3a41b217f75c3f5c))
* **builtins:** bump desire-path to 0.18.0 (aegis-1i5h1j.5) ([#450](https://github.com/intigraph/tambo/issues/450)) ([c4d9e53](https://github.com/intigraph/tambo/commit/c4d9e53c6bf7cd0a8a110f00f5dac055abdbb073))
* **builtins:** bump yupana to 0.28.1 (aegis-1i5h1j.5) ([#449](https://github.com/intigraph/tambo/issues/449)) ([63050a3](https://github.com/intigraph/tambo/commit/63050a316dabc90e8a4efd98233d04b6ab61af31))
* **members:** bump shuttle to 0.13.6 (aegis-1i5h1j.5) ([#448](https://github.com/intigraph/tambo/issues/448)) ([0b78328](https://github.com/intigraph/tambo/commit/0b78328e1a1fa8563005887a25343b85180f4cea))
* **verify:** set the Quipu namespace for question fixtures ([#451](https://github.com/intigraph/tambo/issues/451)) ([66dab43](https://github.com/intigraph/tambo/commit/66dab43cf473ec5fa84a4363de81a0fbeecd6f5c))

## [0.19.19](https://github.com/intigraph/tambo/compare/v0.19.18...v0.19.19) (2026-12-24)


### Bug Fixes

* **check-updates:** compare Quipu with the reviewed pin ([#441](https://github.com/intigraph/tambo/issues/441)) ([98250b8](https://github.com/intigraph/tambo/commit/98250b88b486d03a6b112332377f54745e1a1022))

## [0.19.18](https://github.com/intigraph/tambo/compare/v0.19.17...v0.19.18) (2026-12-24)


### Bug Fixes

* **builtins:** bump bobbin to 0.38.6 (aegis-1i5h1j.5) ([#434](https://github.com/intigraph/tambo/issues/434)) ([8f3c237](https://github.com/intigraph/tambo/commit/8f3c2370b8ef83a92cf6b4bdbf96f7666365b696))
* **builtins:** bump camayoc to 0.1.20 (aegis-1i5h1j.5) ([#437](https://github.com/intigraph/tambo/issues/437)) ([a48cd71](https://github.com/intigraph/tambo/commit/a48cd71d41017ea6449ef0904fd8b23997b14f32))
* **builtins:** bump desire-path to 0.15.5 (aegis-1i5h1j.5) ([#436](https://github.com/intigraph/tambo/issues/436)) ([9a01171](https://github.com/intigraph/tambo/commit/9a011716b22d0d17b6cac97246f2b82d39571f7c))
* **builtins:** bump yupana to 0.27.0 (aegis-1i5h1j.5) ([#435](https://github.com/intigraph/tambo/issues/435)) ([8d6abb1](https://github.com/intigraph/tambo/commit/8d6abb19f3f54e154d0a0dd97ab47b0347ef9949))
* **members:** bump seeds to 0.47.2 (aegis-1i5h1j.5) ([#432](https://github.com/intigraph/tambo/issues/432)) ([6d08b1a](https://github.com/intigraph/tambo/commit/6d08b1a6fa55d1a2b700e6cf70cd50de43ce54db))
* **members:** bump shuttle to 0.13.5 (aegis-1i5h1j.5) ([#433](https://github.com/intigraph/tambo/issues/433)) ([8c729da](https://github.com/intigraph/tambo/commit/8c729da8b106b97653ccb8e370cc59ff41c68cf9))
* **package:** read the linked Homebrew keg, not the oldest one ([#440](https://github.com/intigraph/tambo/issues/440)) ([ccc718e](https://github.com/intigraph/tambo/commit/ccc718e4253d3040764d5724ca72414053a8a354))

## [0.19.17](https://github.com/intigraph/tambo/compare/v0.19.16...v0.19.17) (2026-12-23)


### Bug Fixes

* **memory:** verify memory-owned settings instead of whole shared files ([#430](https://github.com/intigraph/tambo/issues/430)) ([732159d](https://github.com/intigraph/tambo/commit/732159da6d738a6df5ecd2097028de38e62995e7))

## [0.19.16](https://github.com/intigraph/tambo/compare/v0.19.15...v0.19.16) (2026-12-23)


### Bug Fixes

* **release:** skip APT notification when its token is absent ([#428](https://github.com/intigraph/tambo/issues/428)) ([febc2b0](https://github.com/intigraph/tambo/commit/febc2b0eb7a5b4f2f88a820bc066c91b797e1c70))

## [0.19.15](https://github.com/intigraph/tambo/compare/v0.19.14...v0.19.15) (2026-12-22)


### Bug Fixes

* **builtins:** bump desire-path to 0.15.2 (aegis-1i5h1j.5) ([#426](https://github.com/intigraph/tambo/issues/426)) ([c068ef7](https://github.com/intigraph/tambo/commit/c068ef783d945d3c96e3dc381dbcb4dc5b41d50e))
* **members:** bump seeds to 0.44.10 (aegis-1i5h1j.5) ([#425](https://github.com/intigraph/tambo/issues/425)) ([50ca520](https://github.com/intigraph/tambo/commit/50ca520fef6e9c7a9afed915c5ecff2ff4b02661))

## [0.19.14](https://github.com/intigraph/tambo/compare/v0.19.13...v0.19.14) (2026-12-21)


### Bug Fixes

* **builtins:** bump bobbin to 0.38.4 (aegis-1i5h1j.5) ([#422](https://github.com/intigraph/tambo/issues/422)) ([1555f90](https://github.com/intigraph/tambo/commit/1555f90ddde1d73ee0dc7c8d9f40fc8c811215f4))
* **builtins:** bump desire-path to 0.15.0 (aegis-1i5h1j.5) ([#423](https://github.com/intigraph/tambo/issues/423)) ([b1e3e3f](https://github.com/intigraph/tambo/commit/b1e3e3fa02384620324a7e7634679da2cfbef50f))
* **members:** bump seeds to 0.44.7 (aegis-1i5h1j.5) ([#421](https://github.com/intigraph/tambo/issues/421)) ([9274262](https://github.com/intigraph/tambo/commit/9274262d676274ce965c614011fa6ffadcbdeb65))

## [0.19.13](https://github.com/intigraph/tambo/compare/v0.19.12...v0.19.13) (2026-12-20)


### Bug Fixes

* **builtins:** bump camayoc to 0.1.17 (aegis-1i5h1j.5) ([#419](https://github.com/intigraph/tambo/issues/419)) ([5c1cac6](https://github.com/intigraph/tambo/commit/5c1cac687484aae5f1cd347370233cc853a05a16))
* **members:** bump seeds to 0.44.3 (aegis-1i5h1j.5) ([#417](https://github.com/intigraph/tambo/issues/417)) ([b183374](https://github.com/intigraph/tambo/commit/b183374ed68896f90b3867dd51debec9f00d315d))
* **members:** bump shuttle to 0.13.2 (aegis-1i5h1j.5) ([#418](https://github.com/intigraph/tambo/issues/418)) ([1a74129](https://github.com/intigraph/tambo/commit/1a741294dac52129061659c93f250869ffd0b5e0))

## [0.19.12](https://github.com/intigraph/tambo/compare/v0.19.11...v0.19.12) (2026-12-19)


### Bug Fixes

* **builtins:** bump yupana to 0.25.9 (aegis-1i5h1j.5) ([#416](https://github.com/intigraph/tambo/issues/416)) ([d3e41f5](https://github.com/intigraph/tambo/commit/d3e41f56fe2ad27a6390ebc8061f5b4acae3562c))
* **members:** bump seeds to 0.43.9 (aegis-1i5h1j.5) ([#415](https://github.com/intigraph/tambo/issues/415)) ([c241332](https://github.com/intigraph/tambo/commit/c24133229b5a1fc989f17996e1f83a03169604fd))
* **release:** notify the APT publisher after GitHub releases ([#413](https://github.com/intigraph/tambo/issues/413)) ([3b4af76](https://github.com/intigraph/tambo/commit/3b4af7683a4dc676393f6dab8cf43d4e4293896c))

## [0.19.11](https://github.com/intigraph/tambo/compare/v0.19.10...v0.19.11) (2026-12-18)


### Bug Fixes

* **builtins:** bump quipu to 0.19.27 (aegis-1i5h1j.5) ([#411](https://github.com/intigraph/tambo/issues/411)) ([f83f06b](https://github.com/intigraph/tambo/commit/f83f06b5a803afd022acb465e749d59a25bb6f1e))

## [0.19.10](https://github.com/intigraph/tambo/compare/v0.19.9...v0.19.10) (2026-12-17)


### Bug Fixes

* **prime:** wait for complete loopback requests on macOS ([#409](https://github.com/intigraph/tambo/issues/409)) ([80d190e](https://github.com/intigraph/tambo/commit/80d190e89cdb5119fed6ea470acbcd46f641ad20))

## [0.19.9](https://github.com/intigraph/tambo/compare/v0.19.8...v0.19.9) (2026-12-17)


### Bug Fixes

* **builtins:** bump quipu to 0.19.26 (aegis-1i5h1j.5) ([#407](https://github.com/intigraph/tambo/issues/407)) ([69bc94a](https://github.com/intigraph/tambo/commit/69bc94a858843d8b31d44a4a0f0dfaa41ffc7684))
* **members:** bump seeds to 0.43.4 (aegis-1i5h1j.5) ([#405](https://github.com/intigraph/tambo/issues/405)) ([770108c](https://github.com/intigraph/tambo/commit/770108cc28ef7e926f29dee2f34a1601712c691e))
* **members:** bump shuttle to 0.13.1 (aegis-1i5h1j.5) ([#406](https://github.com/intigraph/tambo/issues/406)) ([7d85efd](https://github.com/intigraph/tambo/commit/7d85efd16fc3a48054cd1cbc4f4c82786725ff9d))

## [0.19.8](https://github.com/intigraph/tambo/compare/v0.19.7...v0.19.8) (2026-12-14)


### Bug Fixes

* **builtins:** bump bobbin to 0.38.3 (aegis-1i5h1j.5) ([#401](https://github.com/intigraph/tambo/issues/401)) ([d35f1c3](https://github.com/intigraph/tambo/commit/d35f1c350629f4b414b7665249ab823e55529759))
* **builtins:** bump desire-path to 0.14.4 (aegis-1i5h1j.5) ([#403](https://github.com/intigraph/tambo/issues/403)) ([79e9d20](https://github.com/intigraph/tambo/commit/79e9d201f6ef5866c4f24bca77c6749164149ddb))
* **builtins:** bump quipu to 0.19.24 (aegis-1i5h1j.5) ([#400](https://github.com/intigraph/tambo/issues/400)) ([d44fddc](https://github.com/intigraph/tambo/commit/d44fddce2dba0bf169da0b0514634f39fb276195))
* **builtins:** bump yupana to 0.25.8 (aegis-1i5h1j.5) ([#402](https://github.com/intigraph/tambo/issues/402)) ([e24008f](https://github.com/intigraph/tambo/commit/e24008f3602051a3ab325d29e5efc23ae7c3d598))
* **members:** bump chaski to 0.21.1 (aegis-1i5h1j.5) ([#398](https://github.com/intigraph/tambo/issues/398)) ([9a5aa63](https://github.com/intigraph/tambo/commit/9a5aa6322923cb5fbf57e16d1abd20df6697a45d))
* **members:** bump seeds to 0.43.1 (aegis-1i5h1j.5) ([#399](https://github.com/intigraph/tambo/issues/399)) ([00d987c](https://github.com/intigraph/tambo/commit/00d987c5aabab8ce6ce8cd1af83c181c8c8199ef))

## [0.19.7](https://github.com/intigraph/tambo/compare/v0.19.6...v0.19.7) (2026-12-12)


### Bug Fixes

* **builtins:** bump quipu to 0.19.22 (aegis-1i5h1j.5) ([#395](https://github.com/intigraph/tambo/issues/395)) ([495dc37](https://github.com/intigraph/tambo/commit/495dc371fa55b59caddc34bd984e21237b962e79))
* **builtins:** bump yupana to 0.25.5 (aegis-1i5h1j.5) ([#396](https://github.com/intigraph/tambo/issues/396)) ([454de70](https://github.com/intigraph/tambo/commit/454de700e749d8e05f013ccadf78a3449cfbe80f))
* **members:** bump seeds to 0.38.6 (aegis-1i5h1j.5) ([#394](https://github.com/intigraph/tambo/issues/394)) ([c7301ae](https://github.com/intigraph/tambo/commit/c7301aefc667939c10b94908b2cdfb612bff9206))

## [0.19.6](https://github.com/intigraph/tambo/compare/v0.19.5...v0.19.6) (2026-12-11)


### Bug Fixes

* **pendant:** publish valid repository corpus without aliases ([fd80d2e](https://github.com/intigraph/tambo/commit/fd80d2ec12744eb41d247fe412384d2df1e24971))

## [0.19.5](https://github.com/intigraph/tambo/compare/v0.19.4...v0.19.5) (2026-12-11)


### Bug Fixes

* **builtins:** bump quipu to 0.19.21 (aegis-1i5h1j.5) ([#391](https://github.com/intigraph/tambo/issues/391)) ([ba4aed5](https://github.com/intigraph/tambo/commit/ba4aed5f82bb042a25875df4577fc60e16c28ec5))
* **members:** bump chaski to 0.16.2 (aegis-1i5h1j.5) ([#389](https://github.com/intigraph/tambo/issues/389)) ([daadf87](https://github.com/intigraph/tambo/commit/daadf876ee0e446831e9157d647151f74e8ad7af))
* **members:** bump seeds to 0.38.1 (aegis-1i5h1j.5) ([#390](https://github.com/intigraph/tambo/issues/390)) ([ce4d5ae](https://github.com/intigraph/tambo/commit/ce4d5aefe7fa9ae5e28606e6840229b39e85ddb7))

## [0.19.4](https://github.com/intigraph/tambo/compare/v0.19.3...v0.19.4) (2026-12-10)


### Bug Fixes

* **jobs:** explicitly release policy replacement lock ([#386](https://github.com/intigraph/tambo/issues/386)) ([de02074](https://github.com/intigraph/tambo/commit/de02074e6c6ca6570bded8b420c5d8a1fbe6d0fb))

## [0.19.3](https://github.com/intigraph/tambo/compare/v0.19.2...v0.19.3) (2026-12-10)


### Bug Fixes

* **builtins:** bump quipu to 0.19.19 (aegis-1i5h1j.5) ([#384](https://github.com/intigraph/tambo/issues/384)) ([d4e5288](https://github.com/intigraph/tambo/commit/d4e5288446c849ff590a68ce94cf332699169c73))
* **members:** bump seeds to 0.37.1 (aegis-1i5h1j.5) ([#383](https://github.com/intigraph/tambo/issues/383)) ([ae2bc26](https://github.com/intigraph/tambo/commit/ae2bc26fe1271f3a9022c942f830b854a5a48ccc))

## [0.19.2](https://github.com/intigraph/tambo/compare/v0.19.1...v0.19.2) (2026-12-09)


### Bug Fixes

* **builtins:** bump camayoc to 0.1.13 (aegis-1i5h1j.5) ([#381](https://github.com/intigraph/tambo/issues/381)) ([8c90cf2](https://github.com/intigraph/tambo/commit/8c90cf23e40a9774c6813e2b6d89a1f02dcf352d))
* **builtins:** bump quipu to 0.19.15 (aegis-1i5h1j.5) ([#379](https://github.com/intigraph/tambo/issues/379)) ([6578ab3](https://github.com/intigraph/tambo/commit/6578ab30de9dfbd4531c5515bc9a6e1e99deaf45))
* **builtins:** bump yupana to 0.25.3 (aegis-1i5h1j.5) ([#380](https://github.com/intigraph/tambo/issues/380)) ([7856880](https://github.com/intigraph/tambo/commit/7856880f4404ae47e66b01b4c854d0d234f1b4cb))
* **members:** bump chaski to 0.16.0 (aegis-1i5h1j.5) ([#377](https://github.com/intigraph/tambo/issues/377)) ([410e3bf](https://github.com/intigraph/tambo/commit/410e3bf16673a28390b4bdf274ee33666196e3ab))
* **members:** bump seeds to 0.37.0 (aegis-1i5h1j.5) ([#378](https://github.com/intigraph/tambo/issues/378)) ([9be8d0b](https://github.com/intigraph/tambo/commit/9be8d0b1a780a0d0dbf5b09d11f43e317738247f))

## [0.19.1](https://github.com/intigraph/tambo/compare/v0.19.0...v0.19.1) (2026-12-08)


### Bug Fixes

* **builtins:** bump yupana to 0.25.1 (aegis-1i5h1j.5) ([#374](https://github.com/intigraph/tambo/issues/374)) ([3c06a24](https://github.com/intigraph/tambo/commit/3c06a246b6b43e838b4e8bd9cd30dc853cc1b7b3))
* **members:** bump seeds to 0.36.1 (aegis-1i5h1j.5) ([#373](https://github.com/intigraph/tambo/issues/373)) ([890fe2b](https://github.com/intigraph/tambo/commit/890fe2b6f5b3ce44a443acbf9d3166fafe93edf1))

## [0.19.0](https://github.com/intigraph/tambo/compare/v0.18.10...v0.19.0) (2026-12-07)


### Features

* **yupana:** install the edit guard and its Quipu proof completely ([#363](https://github.com/intigraph/tambo/issues/363)) ([23680f3](https://github.com/intigraph/tambo/commit/23680f3dcf8eef8ba5ea64feab91d14a8bc7fca5))

## [0.18.10](https://github.com/intigraph/tambo/compare/v0.18.9...v0.18.10) (2026-12-07)


### Bug Fixes

* **builtins:** bump bobbin to 0.38.2 ([#367](https://github.com/intigraph/tambo/issues/367)) ([7e4c406](https://github.com/intigraph/tambo/commit/7e4c4065d32d0caa96112dd031770706d2772c98))

## [0.18.9](https://github.com/intigraph/tambo/compare/v0.18.8...v0.18.9) (2026-12-07)


### Bug Fixes

* **builtins:** bump desire-path to 0.14.1 (aegis-1i5h1j.5) ([#369](https://github.com/intigraph/tambo/issues/369)) ([c9a81d0](https://github.com/intigraph/tambo/commit/c9a81d07e94cc731e89b58011040224eecb611d9))
* **builtins:** bump quipu to 0.19.13 (aegis-1i5h1j.5) ([#366](https://github.com/intigraph/tambo/issues/366)) ([0972b1c](https://github.com/intigraph/tambo/commit/0972b1cfa85bea13ed95cc1735b442413251fa75))
* **builtins:** bump yupana to 0.24.4 (aegis-1i5h1j.5) ([#368](https://github.com/intigraph/tambo/issues/368)) ([d879fbb](https://github.com/intigraph/tambo/commit/d879fbb46d5c1fa87d514c7e6bc5a441f2b5ece7))
* **members:** bump chaski to 0.13.1 (aegis-1i5h1j.5) ([#364](https://github.com/intigraph/tambo/issues/364)) ([62d5806](https://github.com/intigraph/tambo/commit/62d5806fa850a0ad13d2b05c9f69daabbbe95cb5))
* **members:** bump seeds to 0.35.8 (aegis-1i5h1j.5) ([#365](https://github.com/intigraph/tambo/issues/365)) ([c8177c0](https://github.com/intigraph/tambo/commit/c8177c08278f852052794f0901460be0e55a98d4))

## [0.18.8](https://github.com/intigraph/tambo/compare/v0.18.7...v0.18.8) (2026-12-05)


### Bug Fixes

* **builtins:** bump yupana to 0.24.3 (aegis-1i5h1j.5) ([#360](https://github.com/intigraph/tambo/issues/360)) ([aae57ed](https://github.com/intigraph/tambo/commit/aae57eda285be8050b608f94622b3d217e4b67f7))
* **members:** bump seeds to 0.35.1 (aegis-1i5h1j.5) ([#359](https://github.com/intigraph/tambo/issues/359)) ([fc8d674](https://github.com/intigraph/tambo/commit/fc8d67440cab3b25896f880e0d8efe58e86da693))

## [0.18.7](https://github.com/intigraph/tambo/compare/v0.18.6...v0.18.7) (2026-12-04)


### Bug Fixes

* **builtins:** bump desire-path to 0.14.0 (aegis-1i5h1j.5) ([#357](https://github.com/intigraph/tambo/issues/357)) ([4692a0c](https://github.com/intigraph/tambo/commit/4692a0c944be8df8e2e8a3aafb32d0a0e23b4f48))
* **builtins:** bump quipu to 0.19.11 (aegis-1i5h1j.5) ([#355](https://github.com/intigraph/tambo/issues/355)) ([227b07e](https://github.com/intigraph/tambo/commit/227b07e5c134b9a198b7456e5aa4ad8c5ae86b27))
* **builtins:** bump yupana to 0.24.2 (aegis-1i5h1j.5) ([#356](https://github.com/intigraph/tambo/issues/356)) ([df04d65](https://github.com/intigraph/tambo/commit/df04d65843a0da78a27cc348ed5341a2199cd05a))
* **members:** bump chaski to 0.12.0 (aegis-1i5h1j.5) ([#353](https://github.com/intigraph/tambo/issues/353)) ([c89a8e0](https://github.com/intigraph/tambo/commit/c89a8e06cce4a712bb66cc70b42a458df54defd2))
* **members:** bump seeds to 0.35.0 (aegis-1i5h1j.5) ([#354](https://github.com/intigraph/tambo/issues/354)) ([50378fc](https://github.com/intigraph/tambo/commit/50378fc0e05415d74fa62542ca07ba1f5703301b))

## [0.18.6](https://github.com/intigraph/tambo/compare/v0.18.5...v0.18.6) (2026-12-03)


### Bug Fixes

* **builtins:** bump quipu to 0.19.10 (aegis-1i5h1j.5) ([#350](https://github.com/intigraph/tambo/issues/350)) ([6cc785e](https://github.com/intigraph/tambo/commit/6cc785e03b0dcd69d6a48b2654a56e2820108fc1))
* **builtins:** bump yupana to 0.24.0 (aegis-1i5h1j.5) ([#351](https://github.com/intigraph/tambo/issues/351)) ([99efac7](https://github.com/intigraph/tambo/commit/99efac7b837a1672e086d4bb94b08ed6bc00ac4e))
* **members:** bump seeds to 0.33.0 (aegis-1i5h1j.5) ([#348](https://github.com/intigraph/tambo/issues/348)) ([29a1bfc](https://github.com/intigraph/tambo/commit/29a1bfc8fa7fb885c58fd41957f77064cb48190d))
* **members:** bump shuttle to 0.12.0 (aegis-1i5h1j.5) ([#349](https://github.com/intigraph/tambo/issues/349)) ([4829543](https://github.com/intigraph/tambo/commit/48295430251c4844cefc53df0f40957e234fc0a0))

## [0.18.5](https://github.com/intigraph/tambo/compare/v0.18.4...v0.18.5) (2026-12-02)


### Bug Fixes

* **members:** bump seeds to 0.31.18 (aegis-1i5h1j.5) ([#346](https://github.com/intigraph/tambo/issues/346)) ([b433a1e](https://github.com/intigraph/tambo/commit/b433a1e98c9596528b976c594c064d3108261cf2))

## [0.18.4](https://github.com/intigraph/tambo/compare/v0.18.3...v0.18.4) (2026-12-01)


### Bug Fixes

* **builtins:** bump bobbin to 0.38.1 (aegis-1i5h1j.5) ([#338](https://github.com/intigraph/tambo/issues/338)) ([8130358](https://github.com/intigraph/tambo/commit/81303583dd9a91de0f206bb29eee152d36123493))
* **builtins:** bump camayoc to 0.1.12 (aegis-1i5h1j.5) ([#339](https://github.com/intigraph/tambo/issues/339)) ([9193cb1](https://github.com/intigraph/tambo/commit/9193cb1a975430ce4adf195e14dc70fc0af18c8a))
* **builtins:** bump quipu to 0.19.8 (aegis-1i5h1j.5) ([#341](https://github.com/intigraph/tambo/issues/341)) ([486b453](https://github.com/intigraph/tambo/commit/486b453f74bee814c71e04429dc3a94137674186))
* **ci:** fetch pinned mdBook through the release API ([#344](https://github.com/intigraph/tambo/issues/344)) ([57ff3f5](https://github.com/intigraph/tambo/commit/57ff3f510b88378f06fc826f67255fd2f0902675))
* **ci:** revalidate pinned mdBook release redirects ([#343](https://github.com/intigraph/tambo/issues/343)) ([e0c8c26](https://github.com/intigraph/tambo/commit/e0c8c26fcea36acf3eac98d37209fb7de0c93243))
* **members:** bump seeds to 0.31.17 (aegis-1i5h1j.5) ([#345](https://github.com/intigraph/tambo/issues/345)) ([cde3135](https://github.com/intigraph/tambo/commit/cde31351601b2b7690be4b8ed295d2b588bca630))
* **members:** bump shuttle to 0.11.0 (aegis-1i5h1j.5) ([#336](https://github.com/intigraph/tambo/issues/336)) ([122e479](https://github.com/intigraph/tambo/commit/122e4790d77b1af3544b6b623d327a0ee554d206))

## [0.18.3](https://github.com/intigraph/tambo/compare/v0.18.2...v0.18.3) (2026-11-29)


### Bug Fixes

* **builtins:** bump desire-path to 0.13.0 (aegis-1i5h1j.5) ([#333](https://github.com/intigraph/tambo/issues/333)) ([646a265](https://github.com/intigraph/tambo/commit/646a265dde2813e8775e062fbe77e1b4b0e47786))
* **builtins:** bump quipu to 0.19.6 (aegis-1i5h1j.5) ([#331](https://github.com/intigraph/tambo/issues/331)) ([798977e](https://github.com/intigraph/tambo/commit/798977e71be5af5a944e4b9b7fcf93feb1fbed24))
* **builtins:** bump yupana to 0.22.0 (aegis-1i5h1j.5) ([#332](https://github.com/intigraph/tambo/issues/332)) ([3e134b8](https://github.com/intigraph/tambo/commit/3e134b86ef16b3202314cf412e6fc2202fca60bd))
* **members:** bump seeds to 0.31.6 (aegis-1i5h1j.5) ([#329](https://github.com/intigraph/tambo/issues/329)) ([aa89810](https://github.com/intigraph/tambo/commit/aa898107c3fc7ac99ec9e960ea6729e49ddd0377))
* **members:** bump shuttle to 0.10.0 (aegis-1i5h1j.5) ([#330](https://github.com/intigraph/tambo/issues/330)) ([30c146f](https://github.com/intigraph/tambo/commit/30c146fffcde895cb7579da69cff15e42c868fd2))

## [0.18.2](https://github.com/intigraph/tambo/compare/v0.18.1...v0.18.2) (2026-11-28)


### Bug Fixes

* **memory:** snapshot a prior bundle against the owner's listed harness default (aegis-9uq.1) ([#326](https://github.com/intigraph/tambo/issues/326)) ([a756b76](https://github.com/intigraph/tambo/commit/a756b76a3e8c8b1698b06a8ad77de8ec64db9be5))

## [0.18.1](https://github.com/intigraph/tambo/compare/v0.18.0...v0.18.1) (2026-11-28)


### Bug Fixes

* **memory:** refuse a rebase across a TOML table header (aegis-9uq.1) ([#323](https://github.com/intigraph/tambo/issues/323)) ([622f3a8](https://github.com/intigraph/tambo/commit/622f3a8298378108c319fcf8bd3703dc9f28b6bf))
* **memory:** refuse a rebase under a table header inserted above the block (aegis-9uq.1) ([#324](https://github.com/intigraph/tambo/issues/324)) ([a791f39](https://github.com/intigraph/tambo/commit/a791f399e9ac29fe567790563c0c55e2752d858a))
* **memory:** resume an interrupted apply over operator edits; make capture-off loud ([#321](https://github.com/intigraph/tambo/issues/321)) ([de5b105](https://github.com/intigraph/tambo/commit/de5b1051856aa0ee59b9f975fa64355a2af3c740))

## [0.18.0](https://github.com/intigraph/tambo/compare/v0.17.2...v0.18.0) (2026-11-27)


### Features

* **bump:** pin the five built-ins as data and add bump-builtin (aegis-mecge2.10) ([#313](https://github.com/intigraph/tambo/issues/313)) ([251b2df](https://github.com/intigraph/tambo/commit/251b2dfed75c93a461d387d606181b9124eb188c))

## [0.17.2](https://github.com/intigraph/tambo/compare/v0.17.1...v0.17.2) (2026-11-27)


### Bug Fixes

* **brew:** bound each brew step and restore the keg link on a hang (aegis-f0ne) ([d202a71](https://github.com/intigraph/tambo/commit/d202a714752002b07cebf4cc45d6bce63106b056))
* **brew:** bound each brew step and restore the keg link on a hang (aegis-f0ne) ([d4ffd1c](https://github.com/intigraph/tambo/commit/d4ffd1c0b0547c3d907174ffcff1a0eba1a9ea81))
* **brew:** keep brew in tambo's group, share one brew budget, relink on success (aegis-f0ne review) ([837fb4f](https://github.com/intigraph/tambo/commit/837fb4fae38d4f23cf16a03f97e068e3511f85da))
* **brew:** never kill a reused pid as a known brew descendant (aegis-f0ne review) ([0c5d916](https://github.com/intigraph/tambo/commit/0c5d916ff1caca83e0372c9033e67baa10db2976))
* **brew:** report a spent budget, fail on a failed relink, kill reparented descendants (aegis-f0ne review) ([228eba7](https://github.com/intigraph/tambo/commit/228eba7fd638f634610aa91fabd47fc32e15d3c9))
* **compat:** count the CABOODLE_BREW test env lines in the legacy-name ledger (aegis-f0ne) ([6be4bf8](https://github.com/intigraph/tambo/commit/6be4bf81528aea1f67fa3a1249e3aa2f42b34508))

## [0.17.1](https://github.com/intigraph/tambo/compare/v0.17.0...v0.17.1) (2026-11-27)


### Bug Fixes

* **camayoc:** pin v0.1.11 and report a stale camayoc CLI as NOT converged (aegis-mecge2.12) ([f2861eb](https://github.com/intigraph/tambo/commit/f2861eb58632d44785d575090c201ab1705a0b9c))
* **camayoc:** pin v0.1.11 and report a stale camayoc CLI as NOT converged (aegis-mecge2.12) ([4ea513d](https://github.com/intigraph/tambo/commit/4ea513dcc0d5833e515f34b67aa5116e5ab7950a))
* **camayoc:** probe ~/.local/bin off PATH and defer the stale-CLI failure in update (aegis-mecge2.12) ([5aedaed](https://github.com/intigraph/tambo/commit/5aedaed4b2190044e84cc3de45978c5741af5c72))
* **share:** surface the failing tool's stderr when a publish command fails ([#307](https://github.com/intigraph/tambo/issues/307)) ([1a709e5](https://github.com/intigraph/tambo/commit/1a709e591f83a0eca37df40dde0b1ac25d042893))
* **yupana:** pin reviewed Yupana to released v0.19.4 (aegis-r1s) ([321e088](https://github.com/intigraph/tambo/commit/321e088a46dff5451c73a0599ce44207b86dc6cd))
* **yupana:** pin reviewed Yupana to released v0.19.4 (aegis-r1s) ([3ebe37f](https://github.com/intigraph/tambo/commit/3ebe37fb3496d6022ef04aae71ca467a8d6f1826))

## [0.17.0](https://github.com/intigraph/tambo/compare/v0.16.0...v0.17.0) (2026-11-26)


### Features

* **doctor:** report Yupana guard state per tenant (aegis-47ca) ([673f3a4](https://github.com/intigraph/tambo/commit/673f3a49fb1d362602112c68ac79fa3b0684c945))
* **doctor:** report Yupana guard state per tenant (aegis-47ca) ([f796ffe](https://github.com/intigraph/tambo/commit/f796ffe32e22e8a39d370cf5f98cfde8f2f9ffec))

## [0.16.0](https://github.com/intigraph/tambo/compare/v0.15.0...v0.16.0) (2026-11-19)


### Features

* **release:** add inert frozen candidate manifest contract ([#285](https://github.com/intigraph/tambo/issues/285)) ([ce85079](https://github.com/intigraph/tambo/commit/ce85079bb9ee8913c3ff22032b50d8427b7a2a47))

## [0.15.0](https://github.com/intigraph/tambo/compare/v0.14.1...v0.15.0) (2026-11-15)


### Features

* **jobs:** add guarded controller runtime replacement transaction ([#283](https://github.com/intigraph/tambo/issues/283)) ([d912466](https://github.com/intigraph/tambo/commit/d91246666901b760ac30aab76cf3f76c27d105a4))

## [0.14.1](https://github.com/intigraph/tambo/compare/v0.14.0...v0.14.1) (2026-11-14)


### Bug Fixes

* **ci:** deduplicate PR checks and cancel superseded runs ([#281](https://github.com/intigraph/tambo/issues/281)) ([6dd0ce8](https://github.com/intigraph/tambo/commit/6dd0ce8af8cd7c6295d32ef380b2a3cf663742a1))
* **jobs:** support exact policy replacement and interrupted provisioning ([#280](https://github.com/intigraph/tambo/issues/280)) ([8a364ef](https://github.com/intigraph/tambo/commit/8a364ef136304c08da6555c5ef250c827cfd3644))

## [0.14.0](https://github.com/intigraph/tambo/compare/v0.13.4...v0.14.0) (2026-11-13)


### Features

* **skills:** publish native pendants and sync pinned profiles ([#276](https://github.com/intigraph/tambo/issues/276)) ([b5f668e](https://github.com/intigraph/tambo/commit/b5f668e5eb739f904d96568bf9807929d80ecc2c))

## [0.13.4](https://github.com/intigraph/tambo/compare/v0.13.3...v0.13.4) (2026-11-11)


### Bug Fixes

* compute install checksums in-process, not via sha256sum on PATH ([#269](https://github.com/intigraph/tambo/issues/269)) ([53476e6](https://github.com/intigraph/tambo/commit/53476e666cffbcf1f81036e843d72ba2d99dd82e))

## [0.13.3](https://github.com/intigraph/tambo/compare/v0.13.2...v0.13.3) (2026-11-10)


### Bug Fixes

* **verify:** give isolated episodes an explicit namespace ([#267](https://github.com/intigraph/tambo/issues/267)) ([75a9afc](https://github.com/intigraph/tambo/commit/75a9afc93313c0842b9a7e1dbb5ae22536304f9d))

## [0.13.2](https://github.com/intigraph/tambo/compare/v0.13.1...v0.13.2) (2026-11-09)


### Bug Fixes

* **camayoc:** pin verified v0.1.6 source release ([#263](https://github.com/intigraph/tambo/issues/263)) ([e076a83](https://github.com/intigraph/tambo/commit/e076a8309a07b29d317429df3a91083adb1e98fe))
* **hooks:** ingest Codex turns through Stop stdin ([#265](https://github.com/intigraph/tambo/issues/265)) ([8360bea](https://github.com/intigraph/tambo/commit/8360bea000a01e9ecc60f1bb3cd1e42633baa0a9))

## [0.13.1](https://github.com/intigraph/tambo/compare/v0.13.0...v0.13.1) (2026-11-07)


### Bug Fixes

* **census:** isolate authenticated release metadata reads ([#257](https://github.com/intigraph/tambo/issues/257)) ([1fb4b50](https://github.com/intigraph/tambo/commit/1fb4b5031a4867c939ddd391eb588fbc185faad3))

## [0.13.0](https://github.com/intigraph/tambo/compare/v0.12.1...v0.13.0) (2026-11-06)


### Features

* **install:** prepare Linux arm64 archive selection ([#258](https://github.com/intigraph/tambo/issues/258)) ([78484a1](https://github.com/intigraph/tambo/commit/78484a131cc458c74f94a1b01675fede99b6819d))

## [0.12.1](https://github.com/intigraph/tambo/compare/v0.12.0...v0.12.1) (2026-11-06)


### Bug Fixes

* **census:** rebind documented installers to current releases ([#255](https://github.com/intigraph/tambo/issues/255)) ([3fb2812](https://github.com/intigraph/tambo/commit/3fb28127542219462c0d52fc7a9107209ff3a85a))

## [0.12.0](https://github.com/intigraph/tambo/compare/v0.11.3...v0.12.0) (2026-11-06)


### Features

* prepare bounded phase-A and own-UID enrollment packets ([#254](https://github.com/intigraph/tambo/issues/254)) ([0c2bb4b](https://github.com/intigraph/tambo/commit/0c2bb4b0cfb9b3c9bf9b3ec7e5eabcfe2a97a3f2))


### Bug Fixes

* **qualification:** require explicit Homebrew formula trust ([#248](https://github.com/intigraph/tambo/issues/248)) ([62b2727](https://github.com/intigraph/tambo/commit/62b2727c14450ccce147e5360663a1e81ea856f2))

## [0.11.3](https://github.com/intigraph/tambo/compare/v0.11.2...v0.11.3) (2026-11-06)


### Bug Fixes

* **update:** preserve exact Quipu runtime aliases through rollback ([#160](https://github.com/intigraph/tambo/issues/160)) ([17206d2](https://github.com/intigraph/tambo/commit/17206d26206b6b1737935405921d022d325c3da4))

## [0.11.2](https://github.com/intigraph/tambo/compare/v0.11.1...v0.11.2) (2026-11-05)


### Bug Fixes

* **ci:** fetch pinned Quipu verifier from canonical repository ([#243](https://github.com/intigraph/tambo/issues/243)) ([8ffeb60](https://github.com/intigraph/tambo/commit/8ffeb603e4bf503976dcc6b93f95dfa0a71c164d))
* **macos:** distinguish implicit controller groups from explicit grants ([#245](https://github.com/intigraph/tambo/issues/245)) ([194bad9](https://github.com/intigraph/tambo/commit/194bad93da758a90eb97fb1b38db7b27ba6af284))

## [0.11.1](https://github.com/intigraph/tambo/compare/v0.11.0...v0.11.1) (2026-11-05)


### Bug Fixes

* **macos:** accept signed system account inventory IDs ([#241](https://github.com/intigraph/tambo/issues/241)) ([509f576](https://github.com/intigraph/tambo/commit/509f576f71f925235a9313b79805dd68c5e738ef))
* **quickstart:** retain newer Bobbin under skip-install ([#244](https://github.com/intigraph/tambo/issues/244)) ([8ca86f7](https://github.com/intigraph/tambo/commit/8ca86f7138fc149f7508dc1fbe9cabe703fadc00))
* **runtime:** ship CA-capable macOS job runtime inputs ([#240](https://github.com/intigraph/tambo/issues/240)) ([6236480](https://github.com/intigraph/tambo/commit/62364807aa6597e11f476a1cf5eb1a590716382a))

## [0.11.0](https://github.com/intigraph/tambo/compare/v0.10.1...v0.11.0) (2026-11-05)


### Features

* add macOS controller packet and pinned job runtime ([#238](https://github.com/intigraph/tambo/issues/238)) ([ebb0a83](https://github.com/intigraph/tambo/commit/ebb0a83b6b130fd88d455d29765dc3e6bc42d55b))

## [0.10.1](https://github.com/intigraph/tambo/compare/v0.10.0...v0.10.1) (2026-11-05)


### Bug Fixes

* preserve repository pendant carriers and pack aliases ([#235](https://github.com/intigraph/tambo/issues/235)) ([46bf1e8](https://github.com/intigraph/tambo/commit/46bf1e8975d206bd13a6f5e8df70f405590d7191))

## [0.10.0](https://github.com/intigraph/tambo/compare/v0.9.0...v0.10.0) (2026-11-05)


### Features

* **hooks:** install and verify the query-first hooks for Claude Code and Codex ([#227](https://github.com/intigraph/tambo/issues/227)) ([82f710e](https://github.com/intigraph/tambo/commit/82f710e4723a56f5f1160bc9412c4ee91689fa71))


### Bug Fixes

* require pinned embedding providers in repository shares ([#233](https://github.com/intigraph/tambo/issues/233)) ([0461437](https://github.com/intigraph/tambo/commit/04614379596614e4aa5acc39576bce3b2356a6b8))

## [0.9.0](https://github.com/intigraph/tambo/compare/v0.8.0...v0.9.0) (2026-11-04)


### Features

* **packs:** name stack-map entities under w3id.org/intigraph/tambo ([#221](https://github.com/intigraph/tambo/issues/221)) ([76f63a2](https://github.com/intigraph/tambo/commit/76f63a2e00b01d92c30c99c86a59f02dc5160572))


### Bug Fixes

* bootstrap Seeds instead of the legacy tracker ([#225](https://github.com/intigraph/tambo/issues/225)) ([3c6688f](https://github.com/intigraph/tambo/commit/3c6688ff6b3b117185a5bafc8dd2776f80be663f))
* **compat:** drop the vision line [#224](https://github.com/intigraph/tambo/issues/224) removed from the legacy-name ledger ([#226](https://github.com/intigraph/tambo/issues/226)) ([a3b6765](https://github.com/intigraph/tambo/commit/a3b676560c0ba54e3b390ca0ede995c6d1c6c79a))
* **macos:** accept native dscl properties and honor packet directory modes ([#222](https://github.com/intigraph/tambo/issues/222)) ([517f6c7](https://github.com/intigraph/tambo/commit/517f6c7c6b0522be33792e3818da90a2dd7c7b34))

## [0.8.0](https://github.com/intigraph/tambo/compare/v0.7.1...v0.8.0) (2026-11-02)


### Features

* **jobs:** prepare a pinned Mac account operator packet ([#212](https://github.com/intigraph/tambo/issues/212)) ([b196d44](https://github.com/intigraph/tambo/commit/b196d441c2cbe29ebbeb110212663bd2ca3dcb42))


### Bug Fixes

* **compat:** classify the eight drifted legacy-name files ([#217](https://github.com/intigraph/tambo/issues/217)) ([36eb5a5](https://github.com/intigraph/tambo/commit/36eb5a5366310fc850d7dde2c8cbe4f16bc169d9))
* **demos:** keep the prompt colour on every row of a wrapped command ([#218](https://github.com/intigraph/tambo/issues/218)) ([c4406c9](https://github.com/intigraph/tambo/commit/c4406c9a94f874059812a2c4ee63a448ca273986))
* **install:** install Camayoc from intigraph/camayoc ([#215](https://github.com/intigraph/tambo/issues/215)) ([d1e0f48](https://github.com/intigraph/tambo/commit/d1e0f48feae89605ea7c01df9289fc31e414e15b))

## [0.7.1](https://github.com/intigraph/tambo/compare/v0.7.0...v0.7.1) (2026-10-30)


### Bug Fixes

* **tests:** keep brew PATH fixture aligned with seeds pin (aegis-ko21) ([#209](https://github.com/intigraph/tambo/issues/209)) ([b40e46a](https://github.com/intigraph/tambo/commit/b40e46a8202062151c9102a13c6ee5681b7b1d87))

## [0.7.0](https://github.com/intigraph/tambo/compare/v0.6.4...v0.7.0) (2026-10-28)


### Features

* **install:** wire camayoc's memory-file redirect hook into Claude and Codex, with verify (aegis-gshu.1) ([#202](https://github.com/intigraph/tambo/issues/202)) ([610cbe6](https://github.com/intigraph/tambo/commit/610cbe69eba94109b94a22513d121f5682f70c65))
* **memory:** plan/apply/restore/verify for the agent-memory setup (aegis-gshu.9) ([#203](https://github.com/intigraph/tambo/issues/203)) ([76ee7c8](https://github.com/intigraph/tambo/commit/76ee7c88a02fbd9c61414587563caa339706699a))
* **prime:** rikuy brief site reachability in tambo prime (aegis-sp21) ([#201](https://github.com/intigraph/tambo/issues/201)) ([3ce2863](https://github.com/intigraph/tambo/commit/3ce2863e5f7790686e6e97c125c520b6f53642b8))
* **prime:** stack prime contract and tambo prime ([#200](https://github.com/intigraph/tambo/issues/200)) ([4cbc9b3](https://github.com/intigraph/tambo/commit/4cbc9b3bd46065270efe816eba8e9ec0719b142c))


### Bug Fixes

* reconcile the reviewed product-name inventory ledger (aegis-i0p2) ([#198](https://github.com/intigraph/tambo/issues/198)) ([3973eda](https://github.com/intigraph/tambo/commit/3973edaa8c8458cfb6d21e26f5c5e513e143b394))

## [0.6.4](https://github.com/intigraph/tambo/compare/v0.6.3...v0.6.4) (2026-10-27)


### Bug Fixes

* **update-self:** follow GitHub renames and read intigraph/tambo ([#196](https://github.com/intigraph/tambo/issues/196)) ([df6454e](https://github.com/intigraph/tambo/commit/df6454e980c9a702978e9d707ffae5eef702025a))

## [0.6.3](https://github.com/intigraph/tambo/compare/v0.6.2...v0.6.3) (2026-10-25)


### Bug Fixes

* **stack:** pin Bobbin 0.30.0, Yupana 0.16.2, Desire Path v0.10.0 and Shuttle 0.6.1 ([#193](https://github.com/intigraph/tambo/issues/193)) ([39c134d](https://github.com/intigraph/tambo/commit/39c134df8e8eb279a70aa33ca0fc7a522f221c17))

## [0.6.2](https://github.com/intigraph/tambo/compare/v0.6.1...v0.6.2) (2026-10-24)


### Bug Fixes

* **hooks:** refresh the shipped Yupana bundle to 0.15.4 ([#190](https://github.com/intigraph/tambo/issues/190)) ([bcf91fc](https://github.com/intigraph/tambo/commit/bcf91fc36c75417b9fb758e081bb8bad9d3fbcf4))

## [0.6.1](https://github.com/intigraph/tambo/compare/v0.6.0...v0.6.1) (2026-10-23)


### Bug Fixes

* **release:** record pendant admission and verify only when admitted ([#186](https://github.com/intigraph/tambo/issues/186)) ([45b2ffb](https://github.com/intigraph/tambo/commit/45b2ffb4d8802d9ec7310d03b6269195ad94db7b))

## [0.6.0](https://github.com/intigraph/tambo/compare/v0.5.0...v0.6.0) (2026-10-23)


### Features

* add repository knowledge pendant source ([#172](https://github.com/intigraph/tambo/issues/172)) ([6db2109](https://github.com/intigraph/tambo/commit/6db2109095785981ced864106c14a0a6949636cd))


### Bug Fixes

* complete Tambo branding and preserve compatibility contracts ([#173](https://github.com/intigraph/tambo/issues/173)) ([032919c](https://github.com/intigraph/tambo/commit/032919cca58cb656da69cf09c46e6af57e8a0482))
* **knowledge:** stop witnessing Cargo.toml, which every release rewrites ([#185](https://github.com/intigraph/tambo/issues/185)) ([154fbb0](https://github.com/intigraph/tambo/commit/154fbb05c6b90948bcf69d2df6e619ad92667123))
* **release:** use canonical Tambo owner and retain repository guard ([#183](https://github.com/intigraph/tambo/issues/183)) ([60744cf](https://github.com/intigraph/tambo/commit/60744cf5fbfa5eba724b38818c8b1a7a12b780c3))
* **share:** publish and verify the repository share as intigraph/tambo ([#184](https://github.com/intigraph/tambo/issues/184)) ([8ed2f2d](https://github.com/intigraph/tambo/commit/8ed2f2d8b5fa8cdba2b3ee6d911877d20a460cc3))

## [0.5.0](https://github.com/scbrown/tambo/compare/v0.4.0...v0.5.0) (2026-10-21)


### Features

* **members:** declare explicit compatible identity alternatives ([#174](https://github.com/scbrown/tambo/issues/174)) ([7ca1260](https://github.com/scbrown/tambo/commit/7ca1260652c384653e271fa0b67abed51b19e330))

## [0.4.0](https://github.com/scbrown/tambo/compare/v0.3.7...v0.4.0) (2026-10-19)


### Features

* **pendants:** select native monorepo project shares by checkout ([#167](https://github.com/scbrown/tambo/issues/167)) ([fe969dd](https://github.com/scbrown/tambo/commit/fe969dd7e9439dd6f50c9d9484f41f72cd7d4f77))
* **pendants:** sync repository packs with opt-in hooks ([#165](https://github.com/scbrown/tambo/issues/165)) ([6054a00](https://github.com/scbrown/tambo/commit/6054a00fbeeedc9541c9049d40b8d2f19ca73b14))
* **trust:** expose endpoint decisions for federation consumers ([#168](https://github.com/scbrown/tambo/issues/168)) ([70199b4](https://github.com/scbrown/tambo/commit/70199b472793ff94e1639c3d9c1b405ac1b3396d))

## [0.3.7](https://github.com/scbrown/tambo/compare/v0.3.6...v0.3.7) (2026-10-17)


### Bug Fixes

* **packages:** verify manifest members through package launchers ([#161](https://github.com/scbrown/tambo/issues/161)) ([ed418d9](https://github.com/scbrown/tambo/commit/ed418d9fd3e8c74ee8c4754967e060ff8262a587))

## [0.3.6](https://github.com/scbrown/tambo/compare/v0.3.5...v0.3.6) (2026-10-17)


### Bug Fixes

* **homebrew:** verify the package Quipu pair on PATH ([#158](https://github.com/scbrown/tambo/issues/158)) ([2cbf4c4](https://github.com/scbrown/tambo/commit/2cbf4c44283dea6dc80c2caa412b10eef88e2fb9))

## [0.3.5](https://github.com/scbrown/tambo/compare/v0.3.4...v0.3.5) (2026-10-16)


### Bug Fixes

* **homebrew:** follow stable updates beyond embedded release pins ([d96e4e8](https://github.com/scbrown/tambo/commit/d96e4e86d3dad744bda0214b93e6c5b4e9df6eba))

## [0.3.4](https://github.com/scbrown/tambo/compare/v0.3.3...v0.3.4) (2026-10-16)


### Bug Fixes

* **doctor:** a rejected credential no longer hides the namespace check (aegis-vgu) ([#149](https://github.com/scbrown/tambo/issues/149)) ([00fc5cc](https://github.com/scbrown/tambo/commit/00fc5cc8b72b509965bbb57188ed0d1a569de1c0))
