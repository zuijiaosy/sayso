import { test, expect } from "@playwright/test";

test("the eye button reveals and hides the key without leaving the field", async ({
  page,
}) => {
  await page.goto("/tests/fixtures/secret-input.html");
  const field = page.getByRole("textbox", { name: "API key" });
  const input = page.locator("input");
  await expect(input).toHaveAttribute("type", "password");

  await input.click();
  await input.press("End");
  await input.pressSequentially("-new");
  await page.getByRole("button", { name: "Show key" }).click();
  await expect(input).toHaveAttribute("type", "text");
  await expect(field).toHaveValue("sk-stored-new");
  await expect(input).toBeFocused();
  await expect(page.locator("output")).toHaveText("0");

  await page.getByRole("button", { name: "Hide key" }).click();
  await expect(input).toHaveAttribute("type", "password");

  // Reachable from the keyboard too.
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Show key" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(input).toHaveAttribute("type", "text");
});
