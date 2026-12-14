// `node --test scripts/`：發布說明擷取的測試。
import assert from "node:assert/strict";
import { test } from "node:test";

import { extractSection } from "./extract-changelog.mjs";

const LOG = "# 變更紀錄\n\n## [0.2.1] - 2026-12-12\n\n修正\n\n- 甲\n\n## [0.2.0] - 2026-12-10\r\n\r\n第一版\r\n\n## [0.1.0]\n";

test("只取指定版本一節，不含標題與下一版", () => {
  assert.equal(extractSection(LOG, "0.2.1"), "修正\n\n- 甲");
  assert.equal(extractSection(LOG, "0.2.0"), "第一版");
});

test("找不到版本或該節沒有內容時回 null（不發布沒有說明的版本）", () => {
  assert.equal(extractSection(LOG, "9.9.9"), null);
  assert.equal(extractSection(LOG, "0.1.0"), null);
  // 版號只比對完整的一節標題，0.2 不會誤中 0.2.0
  assert.equal(extractSection(LOG, "0.2"), null);
});
