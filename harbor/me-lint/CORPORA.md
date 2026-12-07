# me-lint evaluation corpora

Public third-party CosmWasm repositories used to measure me-lint, pinned to the exact commit that was scanned, so the runs can be reproduced.
Only aggregate results per corpus are published (see the version x corpus table in `harbor/README.md`). Per-repository findings are kept private: they are not security disclosures and the listed projects were not contacted.
Repositories related to Meta Earth or to other entries in the HARBOR hackathon are not listed; none of the corpora below needed to withhold any (0 repos withheld).
Listing a repository here says nothing about its quality or security.

## Tuning corpus (N1)

used while writing rules; not held-out; 6 repositories.

| repository | commit |
|---|---|
| [CosmWasm/cosmwasm](https://github.com/CosmWasm/cosmwasm/tree/b7da6a4d373f5fdb7cd752f855271ed9909ec1ce) | `b7da6a4d373f5fdb7cd752f855271ed9909ec1ce` |
| [CosmWasm/cw-nfts](https://github.com/CosmWasm/cw-nfts/tree/b11876a65890cf9ee2201f768e81b0a00ae395e9) | `b11876a65890cf9ee2201f768e81b0a00ae395e9` |
| [CosmWasm/cw-plus](https://github.com/CosmWasm/cw-plus/tree/2be5732a555e98d4f7ba759d9f1cd5b8bf126972) | `2be5732a555e98d4f7ba759d9f1cd5b8bf126972` |
| [CosmWasm/cw-tokens](https://github.com/CosmWasm/cw-tokens/tree/1db4b7387953538d7a0123d3732385981d18db57) | `1db4b7387953538d7a0123d3732385981d18db57` |
| [DA0-DA0/dao-contracts](https://github.com/DA0-DA0/dao-contracts/tree/f2b580b5589c859f818ca95af41328638d06c2b8) | `f2b580b5589c859f818ca95af41328638d06c2b8` |
| [public-awesome/launchpad](https://github.com/public-awesome/launchpad/tree/d1388140e33d36402fe30bc90f748f3eca2d3511) | `d1388140e33d36402fe30bc90f748f3eca2d3511` |

## Corpus 2 (held-out)

rules v2; 9 repositories.

| repository | commit |
|---|---|
| [AbstractSDK/abstract](https://github.com/AbstractSDK/abstract/tree/9d5179d1f14bc5864657580da3cf615607e9efaf) | `9d5179d1f14bc5864657580da3cf615607e9efaf` |
| [AndromedaProtocol/andromeda-core](https://github.com/AndromedaProtocol/andromeda-core/tree/68e67741e0a2d497137f193dbd4551b64cd9db25) | `68e67741e0a2d497137f193dbd4551b64cd9db25` |
| [astroport-fi/astroport-core](https://github.com/astroport-fi/astroport-core/tree/c68a9fda725ff7c5782cd1a0d1e0a52465b07633) | `c68a9fda725ff7c5782cd1a0d1e0a52465b07633` |
| [neutron-org/neutron-contracts](https://github.com/neutron-org/neutron-contracts/tree/82b2e86786618a35bcc7678670dbc4bfc7c95bc6) | `82b2e86786618a35bcc7678670dbc4bfc7c95bc6` |
| [neutron-org/neutron-dao](https://github.com/neutron-org/neutron-dao/tree/490bc0695a400151d8f85fc05c721a69f0d0cdc2) | `490bc0695a400151d8f85fc05c721a69f0d0cdc2` |
| [neutron-org/neutron-dev-contracts](https://github.com/neutron-org/neutron-dev-contracts/tree/d42139151409ec14988af3cefcba6877f5604a30) | `d42139151409ec14988af3cefcba6877f5604a30` |
| [osmosis-labs/orderbook](https://github.com/osmosis-labs/orderbook/tree/f49dffce99b2c46284b8ec15de5e16a3efaf4e56) | `f49dffce99b2c46284b8ec15de5e16a3efaf4e56` |
| [neutron-org/slinky-vault](https://github.com/neutron-org/slinky-vault/tree/c594879e454f280d6c3da7bc79e2691b40d1c34b) | `c594879e454f280d6c3da7bc79e2691b40d1c34b` |
| [osmosis-labs/swaprouter](https://github.com/osmosis-labs/swaprouter/tree/736f8685f15fb53f069911d8d306123b1ac50fee) | `736f8685f15fb53f069911d8d306123b1ac50fee` |

## Corpus 3 (held-out)

rules v3; 16 repositories.

| repository | commit |
|---|---|
| [terra-money/alliance-protocol](https://github.com/terra-money/alliance-protocol/tree/caf5127af987fcddb2841afa6cc9d502ec63905f) | `caf5127af987fcddb2841afa6cc9d502ec63905f` |
| [anchor-protocol/anchor-bAsset-contracts](https://github.com/anchor-protocol/anchor-bAsset-contracts/tree/486f1cd495325798f884e19880180a62566b5e48) | `486f1cd495325798f884e19880180a62566b5e48` |
| [archway-network/archway-templates](https://github.com/archway-network/archway-templates/tree/448ecf468286753216e2ac615912ee8df8f60af8) | `448ecf468286753216e2ac615912ee8df8f60af8` |
| [osmosis-labs/bindings](https://github.com/osmosis-labs/bindings/tree/531cf7bd58d90ce4681de84556cc9bda428aec68) | `531cf7bd58d90ce4681de84556cc9bda428aec68` |
| [InjectiveLabs/cw-injective](https://github.com/InjectiveLabs/cw-injective/tree/54c7f4f10b65ffae5b720fc3a6c7efd4bf2feb0f) | `54c7f4f10b65ffae5b720fc3a6c7efd4bf2feb0f` |
| [CosmWasm/cw-template](https://github.com/CosmWasm/cw-template/tree/4f80d6df70f07e987283ac59da11cd6476e135f4) | `4f80d6df70f07e987283ac59da11cd6476e135f4` |
| [public-awesome/ics721](https://github.com/public-awesome/ics721/tree/57935451ab4f32cda98e44d67cc3c8ba40e3d7f2) | `57935451ab4f32cda98e44d67cc3c8ba40e3d7f2` |
| [Team-Kujira/kujira-rs](https://github.com/Team-Kujira/kujira-rs/tree/7d4987597be72cd67104ab3bf3669acbde8d0226) | `7d4987597be72cd67104ab3bf3669acbde8d0226` |
| [levana-protocol/levana-perps](https://github.com/levana-protocol/levana-perps/tree/b3163b4b1f54edfe314d877b0753067192cb277f) | `b3163b4b1f54edfe314d877b0753067192cb277f` |
| [erisprotocol/liquid-staking-contracts](https://github.com/erisprotocol/liquid-staking-contracts/tree/ad7c0cfd9067d99300da67679ba02306f1a3af40) | `ad7c0cfd9067d99300da67679ba02306f1a3af40` |
| [mirror-protocol/mirror-contracts](https://github.com/mirror-protocol/mirror-contracts/tree/56cc6946b9457293ede6aa0feb296ee1d16f6974) | `56cc6946b9457293ede6aa0feb296ee1d16f6974` |
| [DA0-DA0/polytone](https://github.com/DA0-DA0/polytone/tree/f70440a35f12f97a9018849ca7e6d241a53582ce) | `f70440a35f12f97a9018849ca7e6d241a53582ce` |
| [sei-protocol/sei-cosmwasm](https://github.com/sei-protocol/sei-cosmwasm/tree/2d416bfc8ad48ef1190c78bf503bdafb38c6d8d3) | `2d416bfc8ad48ef1190c78bf503bdafb38c6d8d3` |
| [terraswap/terraswap](https://github.com/terraswap/terraswap/tree/0765e9144ebf20da97387a20c9f87d754dc17a34) | `0765e9144ebf20da97387a20c9f87d754dc17a34` |
| [wasmswap/wasmswap-contracts](https://github.com/wasmswap/wasmswap-contracts/tree/cbca1f2bd8088b2ac6784c47a4509227a227c755) | `cbca1f2bd8088b2ac6784c47a4509227a227c755` |
| [White-Whale-Defi-Platform/white-whale-core](https://github.com/White-Whale-Defi-Platform/white-whale-core/tree/f423770cf1ff0ea039ea0cee0e15fcbf54ead79b) | `f423770cf1ff0ea039ea0cee0e15fcbf54ead79b` |

## Corpus 4 (held-out)

rules frozen at v4-frozen; 9 repositories.

| repository | commit |
|---|---|
| [Arena-DAO/arena-smart-contracts](https://github.com/Arena-DAO/arena-smart-contracts/tree/d2b519d7c0e8fee01402a04ce7bbf2fc682b74c3) | `d2b519d7c0e8fee01402a04ce7bbf2fc682b74c3` |
| [astroport-fi/astroport-governance](https://github.com/astroport-fi/astroport-governance/tree/aa9e205ed6d0c8ef4b90b7c3e5718d206de78156) | `aa9e205ed6d0c8ef4b90b7c3e5718d206de78156` |
| [babylonlabs-io/cosmos-bsn-contracts](https://github.com/babylonlabs-io/cosmos-bsn-contracts/tree/5b93a16189477c4095cd9a1eca2ba7d49719cc26) | `5b93a16189477c4095cd9a1eca2ba7d49719cc26` |
| [EuclidProtocol/cw-euclid-core-contracts](https://github.com/EuclidProtocol/cw-euclid-core-contracts/tree/be9843b9d2ccda68aa444afc2f2976e59281f979) | `be9843b9d2ccda68aa444afc2f2976e59281f979` |
| [desmos-labs/desmos-contracts](https://github.com/desmos-labs/desmos-contracts/tree/1a6e52eb10f958770d03d9b52e4104dbafe95ae9) | `1a6e52eb10f958770d03d9b52e4104dbafe95ae9` |
| [KompleTeam/komple-framework](https://github.com/KompleTeam/komple-framework/tree/6c283075b4cca79d287322c55284dc09db08f5c1) | `6c283075b4cca79d287322c55284dc09db08f5c1` |
| [MANTRA-Chain/mantra-dex](https://github.com/MANTRA-Chain/mantra-dex/tree/1698174796bbc09901dae7cc1848d1b9561f2253) | `1698174796bbc09901dae7cc1848d1b9561f2253` |
| [provenance-io/provwasm](https://github.com/provenance-io/provwasm/tree/574020ae5f7d956daa97401d6d9629788a081aef) | `574020ae5f7d956daa97401d6d9629788a081aef` |
| [hashedone/sylvia](https://github.com/hashedone/sylvia/tree/b1f8000569d1819c34aacd459500ed6053d6de60) | `b1f8000569d1819c34aacd459500ed6053d6de60` |

## Corpus 5 (held-out)

rules frozen at v5-frozen; 16 repositories.

| repository | commit |
|---|---|
| [skip-mev/skip-go-cosmwasm-contracts](https://github.com/skip-mev/skip-go-cosmwasm-contracts/tree/fa3bd852056c59c849248bd7dda59d38a2515b64) | `fa3bd852056c59c849248bd7dda59d38a2515b64` |
| [public-awesome/marketplace](https://github.com/public-awesome/marketplace/tree/ae9ffacbf2c61b8f7f6635030bad4cbbea7cfd3c) | `ae9ffacbf2c61b8f7f6635030bad4cbbea7cfd3c` |
| [terra-money/cosmwasm-contracts](https://github.com/terra-money/cosmwasm-contracts/tree/4c50e74933397dc058f78e7d0797ff436bbf7c3e) | `4c50e74933397dc058f78e7d0797ff436bbf7c3e` |
| [sedaprotocol/seda-chain-contracts](https://github.com/sedaprotocol/seda-chain-contracts/tree/536dda558e5b3a6530b23295b47608fce375823c) | `536dda558e5b3a6530b23295b47608fce375823c` |
| [osmosis-labs/transmuter](https://github.com/osmosis-labs/transmuter/tree/a43d8f38bd861c8d78c1af003f16f626a7c40c2a) | `a43d8f38bd861c8d78c1af003f16f626a7c40c2a` |
| [MegaRockLabs/cw-extra](https://github.com/MegaRockLabs/cw-extra/tree/1a83608fedc17ace603bf131cc70ec9d9cab454c) | `1a83608fedc17ace603bf131cc70ec9d9cab454c` |
| [apollodao/cw-dex](https://github.com/apollodao/cw-dex/tree/e5698419b2f30a1538cb7147fa145a36a24713b7) | `e5698419b2f30a1538cb7147fa145a36a24713b7` |
| [srdtrk/cw-ica-controller](https://github.com/srdtrk/cw-ica-controller/tree/d866f8ffd5d25a9787089dee07840aaa74cdd7bd) | `d866f8ffd5d25a9787089dee07840aaa74cdd7bd` |
| [bandprotocol/cw-band](https://github.com/bandprotocol/cw-band/tree/9c4afe32907e5d7a4678b85b772bc2ae860a1b2a) | `9c4afe32907e5d7a4678b85b772bc2ae860a1b2a` |
| [aura-nw/smart-account-sample](https://github.com/aura-nw/smart-account-sample/tree/6da9974f9f9a000786a761d96a747c48c4c2b835) | `6da9974f9f9a000786a761d96a747c48c4c2b835` |
| [disperze/cw-contracts](https://github.com/disperze/cw-contracts/tree/4e714808835a7dc8af4c5868c3fcf93a69dbf893) | `4e714808835a7dc8af4c5868c3fcf93a69dbf893` |
| [MANTRA-Chain/mantra-claimdrop-contract-v2](https://github.com/MANTRA-Chain/mantra-claimdrop-contract-v2/tree/b493ec5231810eb25172c2a69bac10fbea237ae7) | `b493ec5231810eb25172c2a69bac10fbea237ae7` |
| [osmosis-labs/osmosis-rust](https://github.com/osmosis-labs/osmosis-rust/tree/d54162b5aaef9b12f043139723d9cf3c530f9319) | `d54162b5aaef9b12f043139723d9cf3c530f9319` |
| [AtlasDA0/app-contracts](https://github.com/AtlasDA0/app-contracts/tree/4b921920092004f4a79724e3c0db3f7993b64be7) | `4b921920092004f4a79724e3c0db3f7993b64be7` |
| [pegasuszone/pegasus](https://github.com/pegasuszone/pegasus/tree/9c8655679cc4360e12303d3f552015a711fc4f27) | `9c8655679cc4360e12303d3f552015a711fc4f27` |
| [MegaRockLabs/cw-tba](https://github.com/MegaRockLabs/cw-tba/tree/1eb97e25deadc90d093ed006c81cc846022272b0) | `1eb97e25deadc90d093ed006c81cc846022272b0` |

## Corpus 6 (held-out)

rules frozen at v6-frozen; 19 repositories.

| repository | commit |
|---|---|
| [Amulet-Finance/contracts-v1](https://github.com/Amulet-Finance/contracts-v1/tree/186d14b62c54d48066f7c2a32fa08a6bb220b6ca) | `186d14b62c54d48066f7c2a32fa08a6bb220b6ca` |
| [babylonlabs-io/rollup-bsn-contracts](https://github.com/babylonlabs-io/rollup-bsn-contracts/tree/e8eb40a6b174b5642b1a0c08d2a499a85942b7d7) | `e8eb40a6b174b5642b1a0c08d2a499a85942b7d7` |
| [celer-network/cbridge-cowa](https://github.com/celer-network/cbridge-cowa/tree/e0eb0d430e02f0654b6d64c5a0967ade11915de3) | `e0eb0d430e02f0654b6d64c5a0967ade11915de3` |
| [arufa-research/yield-amm-contracts](https://github.com/arufa-research/yield-amm-contracts/tree/adce0e18047cc05fcc7ed7739fe886875fc3d425) | `adce0e18047cc05fcc7ed7739fe886875fc3d425` |
| [CronCats/cw-purrbox](https://github.com/CronCats/cw-purrbox/tree/48e8713a8afc0b083cf48d53267b7f46aca5c129) | `48e8713a8afc0b083cf48d53267b7f46aca5c129` |
| [Gelotto/lottery-contract](https://github.com/Gelotto/lottery-contract/tree/f4ec3b8c13fece39b7baab5834ea252f9e234b09) | `f4ec3b8c13fece39b7baab5834ea252f9e234b09` |
| [Gelotto/cw-thread](https://github.com/Gelotto/cw-thread/tree/042af9a7e0f0836058bd7a6247ed43d3accd085a) | `042af9a7e0f0836058bd7a6247ed43d3accd085a` |
| [crypto-org-chain/cosmwasm-plus-plus](https://github.com/crypto-org-chain/cosmwasm-plus-plus/tree/1c28bb41b8e41297080f1aae7f140554a62ee11e) | `1c28bb41b8e41297080f1aae7f140554a62ee11e` |
| [oraichain/cosmwasm-zero-to-hero](https://github.com/oraichain/cosmwasm-zero-to-hero/tree/37f5b8294b689739e7c466e3a40f82ceb7429408) | `37f5b8294b689739e7c466e3a40f82ceb7429408` |
| [codeninja819/cw721-nft-staking](https://github.com/codeninja819/cw721-nft-staking/tree/4abc0c9a7eee1ba861139a4f99c50e4babf8ba41) | `4abc0c9a7eee1ba861139a4f99c50e4babf8ba41` |
| [Electron-Labs/cw-eth2-lc](https://github.com/Electron-Labs/cw-eth2-lc/tree/735d62de19498fdc4b101cdf1df31d46c416feaf) | `735d62de19498fdc4b101cdf1df31d46c416feaf` |
| [DoraFactory/zk-cosmwasm](https://github.com/DoraFactory/zk-cosmwasm/tree/4cd4681ccccd2f9e3683e7d12b18f182a73c5af7) | `4cd4681ccccd2f9e3683e7d12b18f182a73c5af7` |
| [disperze/cw-osmo](https://github.com/disperze/cw-osmo/tree/f21351d62a91c41a00c564d449d28b424de7e5be) | `f21351d62a91c41a00c564d449d28b424de7e5be` |
| [ebaker/cw-payment-splitter](https://github.com/ebaker/cw-payment-splitter/tree/c90585211adfbdef57759ed9e197782d86f9fa4d) | `c90585211adfbdef57759ed9e197782d86f9fa4d` |
| [terra-money/my-terra-token](https://github.com/terra-money/my-terra-token/tree/d80c1f1652b57b1c3bb8572a4c7d8b715c1c4528) | `d80c1f1652b57b1c3bb8572a4c7d8b715c1c4528` |
| [Snedashkovsky/cw-on-chain-registry](https://github.com/Snedashkovsky/cw-on-chain-registry/tree/bf2756f383edcd9cc86f74a0b19cabd4fcead1d3) | `bf2756f383edcd9cc86f74a0b19cabd4fcead1d3` |
| [LeTurt333/LeBundler](https://github.com/LeTurt333/LeBundler/tree/1cf4be52835c715f303d9cc36c117227acfc7aeb) | `1cf4be52835c715f303d9cc36c117227acfc7aeb` |
| [akalmykov/dcw721-contract](https://github.com/akalmykov/dcw721-contract/tree/0f7775a2bce4eef66555d609a2572c64bcafd7da) | `0f7775a2bce4eef66555d609a2572c64bcafd7da` |
| [giansalex/cw-osmo-price](https://github.com/giansalex/cw-osmo-price/tree/ad22df78a50da3d1341d5a42e02e17360f49000f) | `ad22df78a50da3d1341d5a42e02e17360f49000f` |
