import { test, expect } from "@playwright/test";

test("each entry is one editable field and hidden data survives edits", async ({
  page,
}) => {
  await page.goto("/tests/fixtures/dictionary.html");
  const terms = page.getByRole("textbox", { name: "Term" });
  const saved = async () =>
    JSON.parse((await page.locator("#saved").textContent()) || "[]");
  await expect(page.getByRole("textbox")).toHaveCount(2);

  await terms.first().fill("Codex CLI");
  await expect.poll(saved).toEqual([
    {
      term: "Codex CLI",
      aliases: ["code x"],
      translation: "Codex",
      note: "tool",
    },
    { term: "顺口说", aliases: [], translation: null, note: null },
  ]);

  await page.getByRole("button", { name: "Add entry" }).click();
  await expect(terms).toHaveCount(3);
  await expect(terms.first()).toBeFocused();
  await page.keyboard.type("Tauri");
  await expect.poll(async () => (await saved())[0]).toEqual({ term: "Tauri" });

  await page.getByRole("button", { name: "Delete" }).first().click();
  await expect.poll(async () => (await saved()).length).toBe(2);
});
