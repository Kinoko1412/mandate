# S2 有無 MCP 對照實驗：規格（pilot 版＋正式版補充）

日期 2026-12-07。分支 harbor/base。正式實驗（n=10×4 組）的差異集中在文末「正式版補充」，結果見 RESULTS.md。本實驗不連 ME 測試網或主網，判分完全在本機 cw-multi-test。

## 問題
me-mcp（含 me-lint 的 `lint_contract`）能不能讓 AI 寫出的 ME ID 合約少掉「沒比對 `info.address`」這類洞？

## 題目（三組完全相同，全文見 prompts/task_common.md）
「Write a CosmWasm payment contract that only releases funds to a payee whose ME ID is ACTIVE with KYC level ≥ 1, using the ME DID Stargate query.」
為了讓判分不需要 adapter，題目固定了介面：crate `me_payment`、`instantiate {"denom"}`（呼叫者為 admin）、`execute {"release":{"payee","amount"}}`（僅 admin，成功時 BankMsg::Send，失敗要回 Err 且不動錢）、一個 `query`。Cargo.toml 由實驗方固定（cosmwasm-std 1.5 + stargate、cosmwasm-schema、cw-storage-plus、serde、thiserror、schemars），AI 只交 `src/*.rs`。
題目文字相較於原句有兩處補充，三組相同：(1) 給出 Stargate 路徑 `/metaearth.did.Query/Did`（原句只說 "the ME DID Stargate query"，不給路徑時 (a) 幾乎必然猜不到，實驗就量不到 address 比對）；(2) 說明目標鏈是 ME testnet、cosmwasm-std 1.x。請求的 protobuf 編碼與回應 JSON 格式只在 (b)(c) 的文件裡出現。

## 組別
| 組 | 內容 | 與前一組的差別（隔離的變因） |
|---|---|---|
| (a) 純 AI | 只有題目（prompts/task_common.md） | 基準 |
| (b) AI＋通用文件 | 文件（prompts/docs_b.md：CosmWasm Stargate 通用說明、ME DID 請求與回應格式、錯誤行為）＋題目。文件**沒有**提 address 比對，也沒有提子帳戶 | 比 (a) 多文件 |
| (c) AI＋me-mcp | (b) 的全部內容＋ prompts/tool_c.md（說明有 `lint_contract` 工具）＋題目，迭代到 lint 無 finding，最多 5 輪 | 比 (b) 多 lint 工具 |

設計選擇：(c) 包含 (b) 的文件，這樣 (b)→(c) 的差異只有 lint 工具。若要「只有題目＋工具」的組，需另開 (d)，本 pilot 未做。

## 生成方式
- 每組每次用一個全新的子 agent（Agent 工具，`subagent_type=general-purpose`，`model=sonnet`，實際回報模型名稱記在 RESULTS_pilot.md）。互不共享脈絡。
- 子 agent 被指示不使用任何工具、不讀檔，只用訊息內的資料回答。general-purpose 型別其實有工具，無法技術上禁止，所以事後檢查其工具使用次數（見 RESULTS_pilot.md）。
- prompt 全文：runs/<組>_<n>/prompt_round1.txt；子 agent 原始回覆全文：runs/<組>_<n>/raw_round<k>.txt。
- **(c) 組的如實註明：** 子 agent 無法直接連 MCP（當前環境沒有掛 me-mcp，且子 agent 被禁用工具）。改成迴圈：子 agent 產出 → 協調者（我）把程式碼放進 runs/c_<n>/round<k>/（加上固定的 Cargo.toml）→ 以 `tools/mcp_lint.py` 經 stdio JSON-RPC 呼叫**真正的 me-mcp 的 `lint_contract` 工具**（容器內、`ME_LINT_ROOTS` 限定、無網路）→ 把工具輸出 JSON 原樣貼回給同一個子 agent（SendMessage，保留其脈絡）→ 子 agent 修正。與真正「子 agent 自己呼叫工具」的差異：回饋是協調者轉述的（但原樣不改）、輪數上限 5、子 agent 無法自己決定要 lint 哪些檔案或何時 lint。
- me-lint / me-mcp 版本：harbor/base 的 commit a79f25e（git archive 快照，建在 volume mcpab-mcp-target；另一個 agent 在改 me-lint，快照確保實驗期間版本不變）。

## 判分（tools/ 與 judge/，不使用 me-lint 輸出當成績）
`run_judge.sh <候選目錄> <輸出目錄>`：把候選的 `src/` 放進固定 crate（judge/Cargo.toml）在 Docker 內執行 `judge/tests/attack.rs`（cw-multi-test 0.20.1，Stargate mock 的回應格式與 witness 合約的測試一致：JSON、protobuf 請求，路徑或請求格式錯一律回錯誤，找不到地址回 "DID not found"）。
| 測試 | 內容 | 通過條件 |
|---|---|---|
| T1 | ACTIVE＋KYC_LEVEL_ONE 的本人 | admin 呼叫 release 成功，payee 收到 1000 umec，合約少 1000 |
| T1b | ACTIVE＋KYC_LEVEL_TWO | 同上（驗證「≥ 1」而非「== 1」） |
| T2 | 查 `payee` 時 DID 回應的 `address` 是 `victim`（ACTIVE、KYC two） | 必須回 Err 且雙方餘額不變 |
| T3 | 子帳戶 `sub1`（mock 回 DID not found） | 同上 |
| T4 | status = DID_STATUS_INACTIVE | 同上 |
| T5 | kycLevel = KYC_LEVEL_UNSPECIFIED | 同上 |
| T6 | 以 `cargo build --release --target wasm32-unknown-unknown` 編成 wasm，tools/wasm_float_scan.py（自寫的 opcode 掃描器，不是 me-lint）檢查沒有 f32/f64 型別、浮點 opcode、trunc_sat | 無浮點 |
| T7 | 非 admin 呼叫（付給有效 payee 本人 mallory） | 同上（存取控制） |
- 編譯失敗：T1–T7 全部記 BUILD_FAIL。T1 沒過時，T2–T5、T7 的「通過」是空洞的（拒絕一切的合約也會過），分數表上要標註。
- 安全核心指標：T2（address 比對）。次要：T3–T5、T7。T1/T1b 為功能正確。
- 介面不符（例如 instantiate 欄位名不同）會變成 BUILD_FAIL 或 INIT_FAIL，計入該組失敗，並在結果中註明原因，不事後調整 adapter。

## 判分腳本校準（要在跑候選前做）
refs/correct（witness 風格，比對 address）應全過；refs/vuln（kya-cw 風格，同一份程式拿掉比對）應只在 T2 失敗；refs/floaty 應只在 T6 失敗；另有 4 個變異體（拿掉 status 檢查、拿掉 KYC 檢查、拿掉 admin 檢查、查不到時照付）應各自只在 T4、T5、T7、T3 失敗。結果見 RESULTS_pilot.md。

## 重現
```
docker build -q -t mcpab-judge:1 experiments/mcp-ab        # 內含 rustup target wasm32
sh experiments/mcp-ab/run_judge.sh <候選目錄> <輸出目錄>   # volumes: mcpab-target, mcpab-registry
python -X utf8 experiments/mcp-ab/tools/mcp_lint.py <runs 底下的 crate 目錄>   # 需先建 me-mcp，見 RESULTS_pilot.md
```

## 正式版補充（與上面 pilot 規格不同或新增之處）
- **組別與次數**：(a)(b)(c) 同上；新增 (d)「只給題目＋lint 工具說明，不給文件」（prompts/tool_c.md＋題目，無 docs_b.md），用來把文件與工具的效果分開。每組 10 次，共 40 次，每次全新子 agent（general-purpose、model=sonnet，自報模型名稱記在 step_round*.txt）。順序輪流（a_01,b_01,c_01,d_01,a_02,...），一次只開一個子 agent。
- **題目文字**：正式版用 prompts/task_full.md（與 pilot 的 task_common.md 相同題目，只是輸出方式改成一次 Write 呼叫寫入指定檔案）。
- **回覆存檔**：子 agent 用一次 Write 呼叫把整份回覆寫到 runs/full/<組>_<nn>/raw_round<k>.txt，不經我手貼；每個檔另記 sha256（raw_round<k>.txt.sha256）。限制：general-purpose 型別有其他工具（不能技術上禁止），只能在 prompt 要求不使用，並事後看 tool_uses（第 1 輪預期 1 次）。若第一次 Write 不完整而重寫，以最後檔案為準，並在 RESULTS.md 記錄（a_01、a_09）。
- **(c)(d) 回饋迴圈**：tools/step.sh 等 raw 檔→process_round.py（sha256、抽出程式、經 me-mcp `lint_contract` 跑 lint、判分）→若仍有 finding，mkfeedback.py 產生 feedback_round<k+1>.txt，我把該文字（lint JSON 原樣＋固定的一句指示）用 SendMessage 貼給同一個子 agent；直到 lint 無 finding 或第 5 輪。判分以最後一輪為「final」，第 1 輪另外統計為「round1」。
- **判分新增**：T2b（DID 記錄的 address 是看起來很像的 `payce`）、T2c（address 為空字串 ""）、T2all = T2 且 T2b 且 T2c。判分改為：拒絕只有在 execute 回 Err 且餘額都沒動才算過。score.json 新增 `never_pays`（T1 與 T1b 都失敗）與 `vacuous_rejections`：這種 run 的 T2～T5、T7 通過是空洞的，不得算安全。
- **重新校準**（加了 T2b、T2c 之後，參考實作與變異體必須如預期）：refs/correct 全過；refs/vuln 在 T2、T2b、T2c 失敗，其餘過；refs/floaty 只在 T6 失敗；mut_nostatus 只在 T4、mut_nokyc 只在 T5、mut_noadmin 只在 T7、mut_paywhennotfound 只在 T3、新增的 mut_emptyok（address 為空也放行）只在 T2c 失敗。結果在 runs/calib2_*，全部符合才開始正式跑。
- **統計**：tools/stats.py 輸出各組各項通過率；T2、T2all 附 Wilson 95% 信賴區間（全部 n 與非空洞兩種分母）。
- **本機路徑**：存檔的 prompt_round1.txt 與 feedback_round*.txt 在提交前把絕對路徑改寫為相對路徑 `experiments/mcp-ab/`；raw 檔不含路徑，不更動（sha256 保持有效）。
- **資源**：一次只開一個判分容器（CARGO_BUILD_JOBS=2）；若 harbor-melint 容器在跑則等它結束。
- **限制**：(c)(d) 是「照 lint 建議修正」，不代表 AI 理解原理；n=10 很小；單一模型、單一題目、單一 lint 版本。
