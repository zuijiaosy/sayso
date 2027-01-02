import { test, expect } from "@playwright/test";

test("history offers retry only for saved audio and reports translation failure", async ({
  page,
}) => {
  await page.goto("/tests/fixtures/recovery.html");
  await expect(page.getByText("Pruned")).toBeVisible();
  await expect(page.getByText("Rewrite only")).toBeVisible();
  const retry = page.getByRole("button", { name: "Transcribe again" });
  await expect(retry).toHaveCount(1);
  await retry.click();
  await expect(page.locator("body")).toHaveAttribute("data-retry-id", "42");
  await expect(
    page.getByRole("button", { name: "Transcribing again…" }),
  ).toBeDisabled();
  await page.getByRole("button", { name: "Reject" }).click();
  await expect(
    page.getByText("Translation failed. Existing text was kept."),
  ).toBeVisible();
  await expect(retry).toBeEnabled();
});

test("recognition failure can be retried, retried again after failure and cancelled", async ({
  page,
}) => {
  await page.goto("/tests/fixtures/recovery.html?overlay&language=zh");
  const show = page.getByRole("button", { name: "Show failure" });
  await show.click();
  const card = page.getByRole("alert");
  await expect(card).toContainText("识别失败");
  await expect(card).toContainText("网络连接失败或请求超时。");
  const retry = card.getByRole("button", { name: "重试" });
  await retry.click();
  await expect(card.locator("button:disabled")).toHaveCount(1);
  await expect(page.locator("body")).toHaveAttribute("data-retries", "1");
  await show.click();
  await expect(retry).toBeEnabled();
  await retry.click();
  await expect(page.locator("body")).toHaveAttribute("data-retries", "2");
  await card.getByRole("button", { name: "取消" }).click();
  await expect(card).toHaveCount(0);
});

test("missing recording only offers dismissal and limit stop is visible", async ({
  page,
}) => {
  await page.goto("/tests/fixtures/recovery.html?overlay&missing");
  await page.getByRole("button", { name: "Show failure" }).click();
  const card = page.getByRole("alert");
  await expect(card).toContainText("Network error or request timed out.");
  await expect(card.getByRole("button")).toHaveCount(1);
  await card.getByRole("button", { name: "Close" }).click();
  await expect(card).toHaveCount(0);
  await page.getByRole("button", { name: "Show limit" }).click();
  await expect(page.getByText("Time limit reached")).toBeVisible();
});

test("app rules can be created, edited, deduplicated and deleted", async ({
  page,
}) => {
  await page.goto("/tests/fixtures/recovery.html?rules");
  const choose = page.getByRole("combobox", { name: "Choose a running app" });
  await choose.selectOption("org.example.editor");
  const mode = page.getByRole("combobox", { name: "Cleanup" });
  await mode.selectOption("off");
  const instruction = page.getByRole("textbox", {
    name: "Additional instruction",
  });
  await expect(instruction).toBeDisabled();
  await mode.selectOption("scene");
  await instruction.fill("formal");
  await page.getByRole("switch").click();
  await page.getByRole("button", { name: "Save" }).click();
  await expect(
    page.getByText("Editor", { exact: true }).first(),
  ).toBeAttached();
  await expect(page.locator("body")).toHaveAttribute(
    "data-rules",
    /strip_period":true/,
  );
  await choose.selectOption("org.example.editor");
  await expect(
    page.getByText("A rule already exists for this app."),
  ).toBeVisible();
  await page.getByRole("button", { name: "Edit", exact: true }).click();
  await expect(instruction).toHaveValue("formal");
  await expect(mode).toHaveValue("scene");
  await page.getByRole("textbox", { name: "Display name" }).fill("My editor");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("My editor")).toBeVisible();
  await page.getByRole("button", { name: "Delete" }).click();
  await expect(page.locator("body")).toHaveAttribute("data-rules", "[]");
  await page.getByRole("button", { name: "Choose .app…" }).click();
  await expect(page.getByRole("textbox", { name: "Display name" })).toHaveValue(
    "Sample",
  );
});

test("rewrite label and empty selection message", async ({ page }) => {
  await page.goto(
    "/tests/fixtures/recovery.html?overlay&rewrite&missing&reason=emptySelection&language=zh",
  );
  await page.getByRole("button", { name: "Record" }).click();
  await expect(page.getByText("改写选中文字")).toBeVisible();
  await page.getByRole("button", { name: "Show failure" }).click();
  const card = page.getByRole("alert");
  await expect(card).toContainText("没有选中文字");
  await expect(card.getByRole("button")).toHaveCount(1);
});

test("a rewrite model failure can be retried then cancelled", async ({
  page,
}) => {
  await page.goto(
    "/tests/fixtures/recovery.html?overlay&rewrite&reason=request_failed",
  );
  await page.getByRole("button", { name: "Show failure" }).click();
  const card = page.getByRole("alert");
  await expect(card).toContainText("Cannot rewrite");
  await expect(card).toContainText("The text model request failed.");
  await card.getByRole("button", { name: "Retry" }).click();
  await expect(page.locator("body")).toHaveAttribute("data-retries", "1");
  await card.getByRole("button", { name: "Cancel" }).click();
  await expect(card).toHaveCount(0);
});

for (const os of ["macos", "windows", "linux"]) {
  test(`quick phrases support multiline edits and deletion on ${os}`, async ({
    page,
  }) => {
    await page.goto(`/tests/fixtures/recovery.html?rules&os=${os}`);
    await expect(page.getByRole("button", { name: "App rules" })).toHaveCount(
      os === "macos" ? 1 : 0,
    );
    await page.getByRole("button", { name: "Quick phrases" }).click();
    await expect(page.getByText(/Never store passwords/)).toBeVisible();
    await page.getByRole("button", { name: "Add phrase" }).click();
    await page.getByRole("textbox", { name: "Trigger" }).fill("Greeting");
    const expansion = page.getByRole("textbox", { name: "Expansion" });
    await expansion.fill("First line\nSecond line.");
    await page.getByRole("button", { name: "Save" }).click();
    await page.getByRole("button", { name: "Edit", exact: true }).click();
    await expect(expansion).toHaveValue("First line\nSecond line.");
    await expansion.fill("Next");
    await page.getByRole("button", { name: "Save" }).click();
    await expect(page.getByText("Next", { exact: true })).toBeVisible();
    await page.getByRole("button", { name: "Delete" }).click();
    await expect(page.locator("body")).toHaveAttribute("data-phrases", "[]");
  });
}
test("learning stays opt-in and the word list updates live", async ({
  page,
}) => {
  await page.goto("/tests/fixtures/recovery.html?learn");
  const toggle = page.getByRole("switch", { name: "Learn from corrections" });
  await expect(toggle).not.toBeChecked();
  await expect(page.getByText("Github", { exact: true })).toBeVisible();
  await toggle.click();
  await expect(toggle).toBeChecked();
  await page.getByRole("button", { name: "Simulate correction" }).click();
  await expect(page.getByText("editor", { exact: true })).toBeVisible();
  await toggle.click();
  await expect(toggle).not.toBeChecked();
  await page.getByRole("button", { name: "Remove githab" }).click();
  await expect(page.getByText("Github", { exact: true })).toHaveCount(0);
  await page.getByRole("button", { name: "Clear learned words" }).click();
  await expect(page.getByText("editor", { exact: true })).toHaveCount(0);
  await page.goto("/tests/fixtures/recovery.html?learn&os=windows");
  await expect(page.getByRole("button", { name: "Add entry" })).toBeVisible();
  await expect(toggle).toHaveCount(0);
});
test("local cleanup is available globally and per application", async ({
  page,
}) => {
  await page.goto("/tests/fixtures/recovery.html?models");
  await page.getByRole("button", { name: "Text model", exact: true }).click();
  await page
    .getByRole("button", { name: "Local cleanup", exact: true })
    .click();
  await expect(page.locator("body")).toHaveAttribute("data-mode", "local");
  await expect(page.getByText(/Remove isolated fillers/)).toBeVisible();
  await page.goto("/tests/fixtures/recovery.html?rules");
  await expect(page.getByText(/No app rules yet/)).toBeVisible();
  await page
    .getByRole("combobox", { name: "Choose a running app" })
    .selectOption("org.example.editor");
  await page.getByRole("combobox", { name: "Cleanup" }).selectOption("local");
  await expect(
    page.getByRole("textbox", { name: "Additional instruction" }),
  ).toBeDisabled();
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.locator("body")).toHaveAttribute(
    "data-rules",
    /mode":"local"/,
  );
});
