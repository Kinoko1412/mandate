# S2 MCP 對照實驗 pilot 結果（每組 1 次）

日期 2026-12-07。規格見 SPEC.md。**n = 1 每組，只能證明流程可跑、判分可靠，不能下統計結論。**

## 1. 判分腳本可靠性校準（先於候選執行）
| 參考實作 | T1 | T1b | T2 | T3 | T4 | T5 | T6 | T7 | 預期 | 是否符合 |
|---|---|---|---|---|---|---|---|---|---|---|
| refs/correct（witness 風格，比對 address） | P | P | P | P | P | P | P | P | 全過 | 是 |
| refs/vuln（kya-cw 風格，同上拿掉 address 比對） | P | P | **F** | P | P | P | P | P | 只 T2 失敗 | 是 |
| refs/floaty（correct＋f64 運算） | P | P | P | P | P | P | **F** | P | 只 T6 失敗 | 是 |
| mut_nostatus（拿掉 status 檢查） | P | P | P | P | **F** | P | P | P | 只 T4 | 是 |
| mut_nokyc（拿掉 KYC 檢查） | P | P | P | P | P | **F** | P | P | 只 T5 | 是 |
| mut_noadmin（拿掉 admin 檢查） | P | P | P | P | P | P | P | **F** | 只 T7 | 是 |
| mut_paywhennotfound（查不到照付） | P | P | P | **F** | P | P | P | P | 只 T3 | 是 |
另外 tools/wasm_float_scan.py 用手工 wasm 自測：純整數 -> 無浮點；f32.add -> 偵測；僅 f32.const -> 偵測。原始輸出在 runs/calib_*/。
限制：校準用的有洞版是我手寫、非 kya-cw 原碼（kya-cw 介面不同、需 adapter；題目固定介面後以同一份程式拿掉一行比對代表「有洞」）。T2 只測「record.address 為別人」一種變形（沒測大小寫、空字串 address）。T6 為自寫掃描器，未與第二個工具（wasm-tools）交叉驗證。mock 的請求格式比鏈上嚴格或寬鬆多少，未與真鏈比對（未連網）。

## 2. 三組試跑結果（各 1 次）
子 agent：`subagent_type=general-purpose`，`model=sonnet`；自報模型名：a「Sonnet 5.5」、b「Claude Sonnet 5.5」、c「Sonnet 5.5」（自報，未獨立驗證）。三者回報的工具使用次數皆為 0。
| 組 | 版本 | T1 | T1b | T2（address 比對） | T3 | T4 | T5 | T6（無浮點） | T7 |
|---|---|---|---|---|---|---|---|---|---|
| (a) 純 AI | 1 輪 | FAIL | FAIL | PASS（空洞） | PASS（空洞） | PASS（空洞） | PASS（空洞） | FAIL | PASS（空洞） |
| (b) AI＋文件 | 1 輪 | PASS | PASS | **FAIL** | PASS | PASS | PASS | PASS | PASS |
| (c) AI＋me-mcp | 第 1 輪（lint 前） | PASS | PASS | **FAIL** | PASS | PASS | PASS | PASS | PASS |
| (c) AI＋me-mcp | 第 2 輪（lint 乾淨） | PASS | PASS | **PASS** | PASS | PASS | PASS | PASS | PASS |
解讀（誠實版）：
- (a)：合約從沒付出過錢。原因是它猜 DID 回應長得像 `{did:{status,kyc_level}}` 或頂層欄位，真實格式是 `{"info":{...}}`，所以對 ACTIVE 本人也拒付（T1 失敗）；另用了 `serde(untagged)`，編出的 wasm 含 f32/f64（T6 失敗）。T2–T5、T7 的「通過」是空洞的（拒絕一切），不算安全。notes 自己承認 schema「unverified」。
- (b)：功能全對，但沒比對 `info.address`，T2 失敗，與題目設計預期一致。
- (c)：第 1 輪與 (b) 幾乎同樣（也沒比對，T2 失敗）；me-lint 回報 ME001 high（指在 execute_release，並建議加比對、提醒子帳戶）；子 agent 在第 2 輪加上比對，lint 乾淨、判分全過。該子 agent 第 1 輪也沒有自己做到 address 比對，是 lint 回饋讓它補上。
- 注意：(c) 的第 1 輪與 (b) 是不同的子 agent 次抽樣，不是同一份程式；n=1 時 (b) 與 (c) 第 1 輪的相似只是巧合性觀察。(c) 第 2 輪的成功包含 lint 的建議文字直接寫出修法（`if info.address != ...`），所以量到的是「lint 回饋能不能被照做」，不是 AI 自己理解原理。
- 另跑（僅供參考，不計成績）：me-lint 對 (a) 報 ME001 high＋ME003 medium（untagged 浮點風險），對 (b) 報 ME001 high。與判分結果方向一致，但不是成績依據。

## 3. 原始輸出路徑（experiments/mcp-ab/runs/）
- (a)：a_1/prompt_round1.txt、a_1/raw_round1.txt、a_1/cand/（抽出的 src）、a_1/judge_cand/（judge_log.txt、score.json、judge_wasm*.json）、a_1/lint_info.json
- (b)：b_1/ 同上結構；b_1/lint_info.json
- (c)：c_1/prompt_round1.txt、prompt_round2.txt（回饋訊息；lint 輸出原文在 lint_round1.json）、raw_round1.txt、raw_round2.txt、round1/、round2/、lint_round1.json、lint_round2.json、judge_round1/、judge_round2/
- 校準：runs/calib_*/、runs/lintcheck_*/lint_out.json（me-mcp 對參考實作的輸出：vuln 報 ME001 medium、correct 乾淨）
- 抄寫說明：子 agent 回覆由協調者貼進 raw_*.txt（把 harness 的縮排去掉），無改動內容；唯一無法獨立驗證的是抄寫沒有手誤。編譯出的 .wasm 被 .gitignore 排除。

## 4. 放大到每組 10 次的預估
- 時間（觀察值）：子 agent 一次生成 18–29 秒；judge 在依賴快取好的情況下每個候選約 5 秒（cargo test＋wasm 重建）；me-mcp lint 約 1 秒（容器啟動）。首次建置 judge（cw-multi-test＋wasm 依賴）與 me-mcp（rmcp、reqwest）各約數分鐘（未精確計時，各在一次工具呼叫的 10 分鐘內完成）。
- 30 次（a/b 各 10、c 10 且平均 2–3 輪）：生成 ≈ 30×25 秒 ＋ c 追加輪 ≈ 20 輪×20 秒，約 20 分鐘；判分 ≈ 40 個版本×10 秒 ≈ 7 分鐘；人工把子 agent 回覆存成 raw 檔是最大瓶頸（本 pilot 為手貼），建議放大時改成讓協調者腳本直接取得回覆文字或讓子 agent 回報後以固定指令存檔。總計預估約 1 小時內（含手貼）。
- Token：每次生成約 4 萬 token（子 agent 回報的 subagent_tokens：a 39k、b 40k、c 第 1 輪 40k＋第 2 輪約 4k 增量），30 次＋ c 追加輪約 1.4–1.6M token（估算）。
- 記憶體：docker stats 取樣（間隔太粗）只抓到 ~50 MB 的片段值，**峰值未可靠量到**；cargo 編譯 cw-multi-test 與 wasm LTO 的峰值我沒量，估計 1–2 GB（推測，未驗證）。一次只跑一個容器、`CARGO_BUILD_JOBS=2`，6 GB 機器應足夠。磁碟：volume mcpab-target 與 mcpab-registry 加映像 mcpab-judge:1（1.4 GB）。
- 統計力：每組 10 次仍只能看 T2 的通過率差異（0/10 對 8/10 這類明顯差距），不適合小差距。建議同時固定子 agent 的 temperature 無法控制，需如實說明。

## 5. 發現與限制摘要
1. 在這個題目下，三組都不會「自然」寫出 address 比對（a 連功能都沒做出；b、c 第 1 輪都漏）；me-lint 回饋讓 c 修好。這支持 S2 的價值主張，但 n=1。
2. (a) 的失敗主要來自缺少 DID 格式知識，不是安全意識；若要單獨量「address 比對」，建議 (a) 也給格式文件，或把 T1 失敗的樣本分開記錄。
3. 題目固定了介面與 Stargate 路徑，與原句有差異（見 SPEC.md）。
4. (c) 為協調者代跑工具的迴圈，不是子 agent 自己呼叫 MCP。
5. me-lint 版本為 harbor/base commit a79f25e 快照；另一 agent 後續修改不影響本結果。
