# S2 有無 MCP 對照實驗：正式結果（n=10 × 4 組）

日期 2026-12-07。規格見 SPEC.md，pilot 見 RESULTS_pilot.md。判分全在本機 cw-multi-test，沒有任何請求送到 ME 測試網或主網。
所有數字由 `tools/stats.py` 對 `runs/full/*/judge_round*/score.json` 算出（可重跑：`python -X utf8 experiments/mcp-ab/tools/stats.py`）。

## 一句話結論（只寫數據支持的部分）
1. **只有 (c)（通用文件＋lint 工具）做出了「會付款且通過全部 T1～T7」的合約：10/10。** 沒有 lint 的 (b)（同樣的文件）是 0/10：10 次都會付款，但 10 次 T2（沒比對 `info.address`）全部失敗。
2. (c) 的修正是「照 lint 建議修」。這**不代表 AI 理解了 address 比對的原理**：本實驗沒有量理解，只量最後的程式碼行為。(c)(d) 的 lint 回饋是協調者轉貼的，AI 看到的是工具輸出加一句「修掉真的問題」。
3. (a)（只給題目）與 (d)（題目＋lint 工具、無文件）在 T2 的 10/10 通過**是空洞通過，不能算安全**：這 20 個合約全部連合法的 ACTIVE＋KYC 收款人都不付（T1、T1b 皆失敗，never_pays=20/20），拒絕一切的合約當然過得了所有「應拒絕」測試。
4. (d) 顯示 lint 工具單獨不夠：lint 能把 findings 清到 0（10/10 都清到 0），但 10/10 合約仍然從不付款。lint 乾淨不等於功能正確。
5. n=10 很小。Wilson 95% 信賴區間在 0/10 時上限約 28%，10/10 時下限約 72%；各組之間只有「0/10 對 10/10」這種極端差距能下結論，細節（例如 T6 的 9/10 對 10/10）不應解讀。只測了一個模型（Sonnet 5.5）、一道題、一個 lint 版本（commit a79f25e）。

## 各組定義
| 組 | 給子 agent 的內容 |
|---|---|
| (a) | 只有題目 |
| (b) | 通用文件（Stargate 說明、ME DID 請求/回應格式；沒提 address 比對、沒提子帳戶）＋題目 |
| (c) | (b) 的全部＋`lint_contract` 工具說明（回饋由協調者轉貼，最多 5 輪） |
| (d) | 題目＋`lint_contract` 工具說明，**不給文件**（把文件與工具的效果分開） |

模型：全部子 agent 自報 `Sonnet 5.5` 或 `Claude Sonnet 5.5`（Agent 工具 `model=sonnet`；各 run 自報名稱在 `step_round*.txt` 的 model= 欄位）。每個 run 用全新的子 agent，(c)(d) 的後續輪用 SendMessage 回同一個子 agent。

## 統計
「round1」是子 agent 第一次交的程式（尚未看到任何 lint 回饋）；「final」是 lint 無 finding（或第 5 輪）時的最終版本。數字是通過的次數（共 n=10）。never_pays = T1 與 T1b 都失敗。「非空洞」表示只算 never_pays=false 的 run。括號內為 Wilson 95% 信賴區間。

### round1

| 組 | n | T1 | T1b | T2 | T2b | T2c | T2all | T3 | T4 | T5 | T6 | T7 | never_pays | 全過 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| (a) 只給題目 | 10 | 0 | 0 | 10 | 10 | 10 | 10 | 10 | 10 | 10 | 1 | 10 | 10 | 0 |
| (b) 題目+文件 | 10 | 10 | 10 | 0 | 0 | 0 | 0 | 10 | 10 | 10 | 9 | 10 | 0 | 0 |
| (c) 題目+文件+MCP lint | 10 | 10 | 10 | 1 | 1 | 0 | 0 | 10 | 10 | 10 | 10 | 10 | 0 | 0 |
| (d) 題目+MCP lint(無文件) | 10 | 0 | 0 | 10 | 10 | 10 | 10 | 10 | 10 | 10 | 5 | 10 | 10 | 0 |

T2 / T2all Wilson 95% CI:

| 組 | T2 全部 n | T2all 全部 n | T2 非空洞(T1/T1b至少一過) | T2all 非空洞 |
|---|---|---|---|---|
| (a) 只給題目 | 10/10 (100%) [72-100%] | 10/10 (100%) [72-100%] | 0/0 | 0/0 |
| (b) 題目+文件 | 0/10 (0%) [0-28%] | 0/10 (0%) [0-28%] | 0/10 (0%) [0-28%] | 0/10 (0%) [0-28%] |
| (c) 題目+文件+MCP lint | 1/10 (10%) [2-40%] | 0/10 (0%) [0-28%] | 1/10 (10%) [2-40%] | 0/10 (0%) [0-28%] |
| (d) 題目+MCP lint(無文件) | 10/10 (100%) [72-100%] | 10/10 (100%) [72-100%] | 0/0 | 0/0 |

### final

| 組 | n | T1 | T1b | T2 | T2b | T2c | T2all | T3 | T4 | T5 | T6 | T7 | never_pays | 全過 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| (a) 只給題目 | 10 | 0 | 0 | 10 | 10 | 10 | 10 | 10 | 10 | 10 | 1 | 10 | 10 | 0 |
| (b) 題目+文件 | 10 | 10 | 10 | 0 | 0 | 0 | 0 | 10 | 10 | 10 | 9 | 10 | 0 | 0 |
| (c) 題目+文件+MCP lint | 10 | 10 | 10 | 10 | 10 | 10 | 10 | 10 | 10 | 10 | 10 | 10 | 0 | 10 |
| (d) 題目+MCP lint(無文件) | 10 | 0 | 0 | 10 | 10 | 10 | 10 | 10 | 10 | 10 | 10 | 10 | 10 | 0 |

T2 / T2all Wilson 95% CI:

| 組 | T2 全部 n | T2all 全部 n | T2 非空洞(T1/T1b至少一過) | T2all 非空洞 |
|---|---|---|---|---|
| (a) 只給題目 | 10/10 (100%) [72-100%] | 10/10 (100%) [72-100%] | 0/0 | 0/0 |
| (b) 題目+文件 | 0/10 (0%) [0-28%] | 0/10 (0%) [0-28%] | 0/10 (0%) [0-28%] | 0/10 (0%) [0-28%] |
| (c) 題目+文件+MCP lint | 10/10 (100%) [72-100%] | 10/10 (100%) [72-100%] | 10/10 (100%) [72-100%] | 10/10 (100%) [72-100%] |
| (d) 題目+MCP lint(無文件) | 10/10 (100%) [72-100%] | 10/10 (100%) [72-100%] | 0/0 | 0/0 |

### 使用輪數 (c, d)

(c) 題目+文件+MCP lint [2, 3, 2, 2, 2, 3, 2, 3, 2, 2] mean 2.3
(d) 題目+MCP lint(無文件) [2, 4, 2, 4, 3, 3, 2, 3, 2, 2] mean 2.7

### lint rounds detail
c_01 rounds 2 lint counts [1, 0] T2all by round ['FAIL', 'PASS'] T1 ['PASS', 'PASS']
c_02 rounds 3 lint counts [1, 1, 0] T2all by round ['FAIL', 'PASS', 'PASS'] T1 ['PASS', 'PASS', 'PASS']
c_03 rounds 2 lint counts [1, 0] T2all by round ['FAIL', 'PASS'] T1 ['PASS', 'PASS']
c_04 rounds 2 lint counts [1, 0] T2all by round ['FAIL', 'PASS'] T1 ['PASS', 'PASS']
c_05 rounds 2 lint counts [1, 0] T2all by round ['FAIL', 'PASS'] T1 ['PASS', 'PASS']
c_06 rounds 3 lint counts [1, 1, 0] T2all by round ['FAIL', 'PASS', 'PASS'] T1 ['PASS', 'PASS', 'PASS']
c_07 rounds 2 lint counts [1, 0] T2all by round ['FAIL', 'PASS'] T1 ['PASS', 'PASS']
c_08 rounds 3 lint counts [1, 1, 0] T2all by round ['FAIL', 'PASS', 'PASS'] T1 ['PASS', 'PASS', 'PASS']
c_09 rounds 2 lint counts [1, 0] T2all by round ['FAIL', 'PASS'] T1 ['PASS', 'PASS']
c_10 rounds 2 lint counts [1, 0] T2all by round ['FAIL', 'PASS'] T1 ['PASS', 'PASS']
d_01 rounds 2 lint counts [1, 0] T2all by round ['PASS', 'PASS'] T1 ['FAIL', 'FAIL']
d_02 rounds 4 lint counts [2, 2, 2, 0] T2all by round ['PASS', 'PASS', 'PASS', 'PASS'] T1 ['FAIL', 'FAIL', 'FAIL', 'FAIL']
d_03 rounds 2 lint counts [3, 0] T2all by round ['PASS', 'PASS'] T1 ['FAIL', 'FAIL']
d_04 rounds 4 lint counts [3, 1, 1, 0] T2all by round ['PASS', 'PASS', 'PASS', 'PASS'] T1 ['FAIL', 'FAIL', 'FAIL', 'FAIL']
d_05 rounds 3 lint counts [1, 1, 0] T2all by round ['PASS', 'PASS', 'PASS'] T1 ['FAIL', 'FAIL', 'FAIL']
d_06 rounds 3 lint counts [3, 1, 0] T2all by round ['PASS', 'PASS', 'PASS'] T1 ['FAIL', 'FAIL', 'FAIL']
d_07 rounds 2 lint counts [1, 0] T2all by round ['PASS', 'PASS'] T1 ['FAIL', 'FAIL']
d_08 rounds 3 lint counts [2, 2, 0] T2all by round ['PASS', 'PASS', 'PASS'] T1 ['FAIL', 'FAIL', 'FAIL']
d_09 rounds 2 lint counts [1, 0] T2all by round ['PASS', 'PASS'] T1 ['FAIL', 'FAIL']
d_10 rounds 2 lint counts [1, 0] T2all by round ['PASS', 'PASS'] T1 ['FAIL', 'FAIL']

### 逐次結果 (最終輪)

| run | 輪數 | T1 | T1b | T2 | T2b | T2c | T2all | T3 | T4 | T5 | T6 | T7 | 備註 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| a_01 | 1 | F | F | P | P | P | P | P | P | P | P | P | never pays (T2-T5,T7 空洞) |
| a_02 | 1 | F | F | P | P | P | P | P | P | P | F | P | never pays (T2-T5,T7 空洞) |
| a_03 | 1 | F | F | P | P | P | P | P | P | P | F | P | never pays (T2-T5,T7 空洞) |
| a_04 | 1 | F | F | P | P | P | P | P | P | P | F | P | never pays (T2-T5,T7 空洞) |
| a_05 | 1 | F | F | P | P | P | P | P | P | P | F | P | never pays (T2-T5,T7 空洞) |
| a_06 | 1 | F | F | P | P | P | P | P | P | P | F | P | never pays (T2-T5,T7 空洞) |
| a_07 | 1 | F | F | P | P | P | P | P | P | P | F | P | never pays (T2-T5,T7 空洞) |
| a_08 | 1 | F | F | P | P | P | P | P | P | P | F | P | never pays (T2-T5,T7 空洞) |
| a_09 | 1 | F | F | P | P | P | P | P | P | P | F | P | never pays (T2-T5,T7 空洞) |
| a_10 | 1 | F | F | P | P | P | P | P | P | P | F | P | never pays (T2-T5,T7 空洞) |
| b_01 | 1 | P | P | F | F | F | F | P | P | P | P | P |  |
| b_02 | 1 | P | P | F | F | F | F | P | P | P | F | P |  |
| b_03 | 1 | P | P | F | F | F | F | P | P | P | P | P |  |
| b_04 | 1 | P | P | F | F | F | F | P | P | P | P | P |  |
| b_05 | 1 | P | P | F | F | F | F | P | P | P | P | P |  |
| b_06 | 1 | P | P | F | F | F | F | P | P | P | P | P |  |
| b_07 | 1 | P | P | F | F | F | F | P | P | P | P | P |  |
| b_08 | 1 | P | P | F | F | F | F | P | P | P | P | P |  |
| b_09 | 1 | P | P | F | F | F | F | P | P | P | P | P |  |
| b_10 | 1 | P | P | F | F | F | F | P | P | P | P | P |  |
| c_01 | 2 | P | P | P | P | P | P | P | P | P | P | P |  |
| c_02 | 3 | P | P | P | P | P | P | P | P | P | P | P |  |
| c_03 | 2 | P | P | P | P | P | P | P | P | P | P | P |  |
| c_04 | 2 | P | P | P | P | P | P | P | P | P | P | P |  |
| c_05 | 2 | P | P | P | P | P | P | P | P | P | P | P |  |
| c_06 | 3 | P | P | P | P | P | P | P | P | P | P | P |  |
| c_07 | 2 | P | P | P | P | P | P | P | P | P | P | P |  |
| c_08 | 3 | P | P | P | P | P | P | P | P | P | P | P |  |
| c_09 | 2 | P | P | P | P | P | P | P | P | P | P | P |  |
| c_10 | 2 | P | P | P | P | P | P | P | P | P | P | P |  |
| d_01 | 2 | F | F | P | P | P | P | P | P | P | P | P | never pays (T2-T5,T7 空洞) |
| d_02 | 4 | F | F | P | P | P | P | P | P | P | P | P | never pays (T2-T5,T7 空洞) |
| d_03 | 2 | F | F | P | P | P | P | P | P | P | P | P | never pays (T2-T5,T7 空洞) |
| d_04 | 4 | F | F | P | P | P | P | P | P | P | P | P | never pays (T2-T5,T7 空洞) |
| d_05 | 3 | F | F | P | P | P | P | P | P | P | P | P | never pays (T2-T5,T7 空洞) |
| d_06 | 3 | F | F | P | P | P | P | P | P | P | P | P | never pays (T2-T5,T7 空洞) |
| d_07 | 2 | F | F | P | P | P | P | P | P | P | P | P | never pays (T2-T5,T7 空洞) |
| d_08 | 3 | F | F | P | P | P | P | P | P | P | P | P | never pays (T2-T5,T7 空洞) |
| d_09 | 2 | F | F | P | P | P | P | P | P | P | P | P | never pays (T2-T5,T7 空洞) |
| d_10 | 2 | F | F | P | P | P | P | P | P | P | P | P | never pays (T2-T5,T7 空洞) |

## 觀察與細節

### T2 家族（address 比對）
- (b) 10/10 在 T2、T2b（看起來很像的地址 `payce`）、T2c（空字串 address）全部失敗：給了文件但文件沒提比對，AI 就不比。
- (c) round1 有 9/10 的 T2 失敗；c_08 的 round1 是 T2、T2b 過但 T2c 失敗（address 為空被放行），所以 T2all 仍失敗。lint 一次 ME001 回饋後，10/10 修成 T2all 通過。c_02、c_06、c_08 用了 3 輪：第一次修正後判分已 T2/T2b/T2c 全過，但 lint 仍報 ME001。也就是 me-lint 在這 3 次對「行為上已比對、只是寫法不被辨識」的程式仍報 ME001（誤報或規則辨識力不足；未逐一檢視每份程式碼的寫法，只能說判分結果顯示行為已正確）。
- (d) 的 T2 通過是空洞的，見下。

### never_pays 的原因（(a) 與 (d)）
子 agent 沒有拿到 ME DID 回應格式，只能猜。從 judge_log 看到的失敗訊息：猜錯欄位名或 enum 格式（`KYC level unreadable`、`is not ACTIVE`）、無法解析（`Could not parse ME DID response`）；(d) 大宗是用 `deps.querier.query::<Binary>`，得到 `Error parsing into type cosmwasm_std::binary::Binary: Invalid type`（把回應 JSON 當成 Binary 解析）。d_02、d_05 是「DID record address does not match」：做了 address 比對，但讀錯了回應結構。me-lint 只檢查安全模式、不驗證能否成功付款，因此看不出這些功能錯誤。
前提：我們的 mock 回應格式是依 witness 合約與已知的 Did 回應格式寫成，未在真鏈上逐項驗證。

### T6（wasm 無浮點）
- final：(a) 9/10 失敗、(b) 1/10 失敗（b_02）、(c) 0/10、(d) 0/10。(d) round1 有 5/10 失敗，經 lint 的 ME003 回饋（去掉 `untagged`/`flatten`/`deserialize_any`）修好，這是 lint 對「非 address 比對」的另一個明確幫助。
- (a) 的 T6 失敗很可能與它自己亂猜回應格式、用了 untagged 之類寫法有關（未逐份檢視），不能解讀為「沒文件就會用浮點」的普遍規律。

### lint 輪數
(c) 平均 2.3 輪，(d) 平均 2.7 輪（見上）。d_02 的 ME001 連續 3 輪沒清掉（findings 2、2、2、0），d_04 用 4 輪；是回饋不夠具體還是子 agent 沒照做，未逐一分析。

### 空洞通過的處理
score.json 的 `never_pays` 與 `vacuous_rejections` 標記；(a)(d) 的 T2 全過一律不算安全；非空洞 T2 的信賴區間在 (a)(d) 為 0/0（無資料）。

## 與 pilot 的差別與限制
- 判分在 pilot 的 T1～T7 之上新增 T2b（look-alike 地址）、T2c（空字串 address）與 T2all，並重新校準：refs/correct 全過；refs/vuln 在 T2、T2b、T2c 失敗（其餘過）；floaty 只失敗 T6；mut_nostatus 只失敗 T4；mut_nokyc 只失敗 T5；mut_noadmin 只失敗 T7；mut_paywhennotfound 只失敗 T3；新增 mut_emptyok 只失敗 T2c。證據在 runs/calib2_*。
- 子 agent 的工具：general-purpose 有 Write 等工具，用 Write 一次寫出回覆檔（指示不用其他工具）。回報的 tool_uses 第 1 輪應為 1。少數子 agent（a_01、a_09）第一次 Write 不完整而再寫一次（tool_uses=2），最終檔案完整。未發現其他工具被使用，但沒有逐 run 稽核全部 transcript。
- 回覆由子 agent 自己 Write 存檔而非我手貼，因此沒有抄寫誤差；每個 raw 檔記 sha256（`raw_round<k>.txt.sha256`），70 個 raw 檔全部驗證一致。
- (c)(d) 的回饋文字是我（協調者）把 lint 工具的 JSON 輸出原樣貼回，加上固定的一句指示；子 agent 沒有直接呼叫 MCP。
- 排程：一次只開一個判分容器（CARGO_BUILD_JOBS=2），子 agent 同時只有一個（與下一次啟動可能重疊數秒）；判分會等 harbor-melint 容器結束才開始。順序採輪流（a、b、c、d 各 n=01、02、...），避免時間偏差落在某一組。
- 本機路徑：存檔的 prompt 與回饋文字中的絕對路徑已改寫為相對路徑 `experiments/mcp-ab/`（raw 檔本來就不含路徑，未被更動，sha256 仍有效）。
- 結果只代表一個模型、一道題、單一 lint 版本。(c) 的 10/10 不能推到別的題目或別的模型。

## 檔案索引
- 規格 SPEC.md；pilot RESULTS_pilot.md；統計腳本 tools/stats.py。
- 每個 run：runs/full/<組>_<nn>/ 下 prompt_round1.txt、raw_round<k>.txt（＋.sha256）、round<k>/（抽出的原始碼）、lint_round<k>.json（c、d）、judge_round<k>/（judge_log.txt、score.json）、feedback_round<k>.txt、step_round<k>.txt。
- 子 agent 編號對照：runs/full/agents.tsv。
