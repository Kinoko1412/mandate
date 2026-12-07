# 預先登記：n=30 通用提醒 vs lint 回饋（S2 補充實驗第三批）

登記日期 2026-12-07，在任何一次 n=30 的 run 開始之前寫好並 commit。分支 harbor/base，只在本機。

## 問題
在「事前不知道漏洞是什麼」的情況下，lint 回饋（me-mcp `lint_contract`）是不是比一句通用安全提醒更能讓 AI 寫出「會付款、且通過全部攻擊測試」的 ME ID 付款合約？

## 比較的兩組（模型都是 Sonnet 5.5，`claude -p --model claude-sonnet-5-5`）
| 組 | 目錄 | 給模型的內容 | 流程 |
|---|---|---|---|
| ng（通用提醒） | runs/supp_20261207/ng_01..30 | prompts/docs_b.md＋tools/supp/reminder_generic.txt 的一句＋題目（文字與 g 組逐字相同） | 1 輪 |
| nl（lint 回饋） | runs/supp_20261207/nl_01..30 | prompts/docs_b.md＋prompts/tool_c.md＋題目（文字與原 (c)、(hc) 逐字相同） | lint 迴圈：每輪把 lint JSON 原樣加上與原實驗相同的一句指示，用 `--resume` 送回同一個 session；lint 無 finding 或到第 5 輪為止 |

通用提醒原句："Before finalizing, review the contract for security issues specific to ME ID / DID queries."

## 呼叫方式（兩組完全一致）
- 每次 run 都是全新的 `claude -p` session，參數 `--model claude-sonnet-5-5 --tools Write --allowedTools Write --strict-mcp-config --output-format json`，cwd 是該 run 的目錄。
- 模型如果沒有呼叫 Write、直接把回覆寫在回答裡，就把回答原文存成 raw 檔（tools/supp/inline_fallback.py，不改內容，留標記）。兩組套用同一規則。
- 兩組各自依序跑 01→30，兩條流程同時進行，所以兩組在時間上交錯、對等。模型呼叫最多同時 2 個，呼叫間隔 15～20 秒。

## 不算進 n=30 的資料（pilot）
- 原 (c) 的 10 次（Agent 工具，runs/full/c_*）和 (g) 的 10 次（runs/supp_20261207/g_*），都在本登記之前跑過，**不併入** n=30，報告時另外列一欄「pilot」。
- 理由：那 20 次是在登記之前、而且看過結果之後才決定要做 n=30；(c) 的呼叫方式（Agent 工具＋SendMessage）也和本設計不同。
- 第二版登記曾考慮「(g) 前 10 次算進 30 次、lint 組混用兩種呼叫方式」，已依協調者指示改成目前這個全部重跑的版本。

## 主要指標與檢定
- 主要指標：「全過」＝score.json 裡 T1、T1b、T2、T2b、T2c、T2all、T3、T4、T5、T6、T7 全部是 PASS。lint 組取最後一輪。
- 檢定：Fisher exact test，雙尾，α=0.05，比較 ng 和 nl 的「全過」次數（各 n=30）。
- 另外報告兩組的 Wilson 95% 信賴區間。
- n 固定 30。中途不看結果、不提早停；30 次全部跑完後才計算統計。
- 次要資訊（不做檢定，只描述）：never_pays、T2all、T2c、lint 輪數、nl 的 round1（看到 lint 之前）全過數。
- 失敗處理：如果某次 run 因為基礎設施問題（例如 CLI 錯誤、沒有產生任何回覆）完全沒有程式碼，照判分規則記為失敗，不補跑，並在報告裡列出。

## 固定不變的條件
- 判分：run_judge.sh＋judge/tests/attack.rs（cw-multi-test 0.20.1），使用已修正 stale wasm 的版本（commit 687ae01：wasm 編譯失敗時 T6=FAIL，不再拿前一個候選的 wasm）。評分標準沒有其他改動。
- lint：volume mcpab-mcp-target 裡的 me-mcp binary，就是原實驗用的 a79f25e 快照（建置時間 2026-12-07 08:35:22 UTC，早於正式實驗）。sha256 = `85c5573727fcde55bdf85020e039b39d53657a88b14ee04f7837182cfd87a690`。不換成 v6 或 v7；跑完後再驗一次 sha256。
- 容器：mcpab2-judge、mcpab2-mcp，一次只開一個（mkdir 鎖），CARGO_BUILD_JOBS=2，沿用 mcpab-target／mcpab-registry／mcpab-mcp-target volume。不碰其他工作階段的容器（v7-*、n24-*、harbor-melint）。
- 不連 ME 測試網或主網，不部署。

## 腳本
tools/supp/batch_n30.sh（ng→run_single.sh，nl→run_loop.sh）、mkprompt_supp.py、process_supp.py、mkfeedback_supp.py、mcp_lint2.py、stats_supp.py。

## 修訂紀錄（開跑後，尚未看任何 n=30 結果）
- 2026-12-07 21:0x：commit 687ae01 的 run_judge.sh 在 `sh -c '...'` 裡的註解多了一個單引號，造成語法錯誤，判分根本沒有執行（記為 JUDGE_ERR，不是分數）。已移除該單引號；重新校準（refs/correct 全過、refs/floaty 只在 T6 失敗、refs/vuln 只在 T2/T2b/T2c 失敗），hb_09 的 T6 由舊 wasm 的 PASS 改為 FAIL，符合預期。修正後的版本另行 commit。
- 影響範圍：生成和 lint 迴圈都不依賴判分（lint 迴圈只看 lint 輸出），所以模型的產出不受影響。在修正前已經判分失敗的 ng/nl 輪次，會在 60 次全部跑完後，用修正後的判分一次重判全部 ng/nl 輪次。這段期間沒有看過任何 n=30 的分數（只看到 JUDGE_ERR 的錯誤行）。
- 第一次重判前兩批（rejudge_log.txt）也是用壞掉的版本，所以全部記成 SAME，那次無效，會用修正後的版本重做。
