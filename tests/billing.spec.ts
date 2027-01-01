import { test, expect, type Page } from "@playwright/test";

const open = (page: Page, query: string) =>
  page.goto(`/tests/fixtures/billing.html?${query}`);

test("details show each model's usage and cost, then the total", async ({
  page,
}) => {
  await open(page, "view=details");
  const dialog = page.getByRole("dialog");
  await expect(dialog).toContainText("Billed time11 s");
  await expect(dialog).toContainText("Cost¥0.0022");
  await expect(dialog).toContainText("Input tokens1,776");
  await expect(dialog).toContainText("Of which cached1,280");
  await expect(dialog).toContainText("Output tokens18");
  await expect(dialog).toContainText("Of which failed1");
  await expect(dialog).toContainText("Cost¥0.000594");
  await expect(dialog).toContainText("Total¥0.002794");
  await expect(dialog).not.toContainText("Incomplete");
});

test("a missing price shows as unknown and the total as incomplete", async ({
  page,
}) => {
  await open(page, "view=details&scenario=unpriced");
  const dialog = page.getByRole("dialog");
  await expect(dialog).toContainText("CostUnknownSet a price");
  await expect(dialog).toContainText("Total¥0.0022Incomplete");
});

test("a speech model charged by token shows its tokens", async ({ page }) => {
  await open(page, "view=details&scenario=tokens");
  const dialog = page.getByRole("dialog");
  await expect(dialog).toContainText("Input tokens193");
  await expect(dialog).toContainText("Cost¥0.003088");
  await expect(dialog).not.toContainText("Billed time");
});

test("a local model is free and an entry from before billing is unknown", async ({
  page,
}) => {
  const dialog = page.getByRole("dialog");
  await open(page, "view=details&scenario=local");
  await expect(dialog).toContainText("Total¥0.00");
  await expect(dialog).not.toContainText("Incomplete");

  await open(page, "view=details&scenario=legacy");
  await expect(dialog).toContainText("Input tokens262");
  await expect(dialog).toContainText("TotalUnknownIncomplete");
});

test("prices can be edited, restored and added", async ({ page }) => {
  await open(page, "view=prices");
  await page.getByText("Prices", { exact: true }).click();
  await expect(
    page.getByText("¥0.45 / hour · ¥0.000125 / second"),
  ).toBeVisible();

  await page.getByRole("button", { name: "Edit stepaudio-2.5-asr" }).click();
  const field = page.getByRole("textbox");
  await expect(field).toHaveValue("0.45");
  await field.fill("abc");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(field).toBeVisible();
  await field.fill("0.9");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("¥0.9 / hour · ¥0.00025 / second")).toBeVisible();
  await page.getByRole("button", { name: "Restore default" }).click();
  await expect(
    page.getByText("¥0.45 / hour · ¥0.000125 / second"),
  ).toBeVisible();

  await page.getByRole("button", { name: "Edit my-model" }).click();
  await page.getByRole("textbox", { name: "Input", exact: true }).fill("0.8");
  await page.getByRole("textbox", { name: "Output", exact: true }).fill("2.7");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(
    page.getByText("input ¥0.8, cached ¥0.8, output ¥2.7"),
  ).toBeVisible();
  await page.getByRole("button", { name: "Clear" }).click();
  await expect(page.getByText("No price set")).toBeVisible();
});

test("a model can be added with its own peak price and hours", async ({
  page,
}) => {
  await open(page, "view=prices");
  await page.getByText("Prices", { exact: true }).click();
  await expect(
    page.getByText("Monday to Friday, 9-12, 14-18 (Beijing time)"),
  ).toBeVisible();

  await page.getByRole("button", { name: "Add model" }).click();
  const field = (name: string) =>
    page.getByRole("textbox", { name, exact: true });
  const save = page.getByRole("button", { name: "Save" });
  await expect(page.getByRole("combobox")).toHaveValue("custom");
  await field("Input").fill("1");
  await field("Output").fill("4");
  await field("Model name").fill("my-model");
  await save.click(); // already in the list
  await expect(save).toBeVisible();

  await field("Model name").fill(" org/new-model ");
  await page.getByRole("switch", { name: "Separate peak price" }).click();
  await field("Off-peak Cached input").fill("0.02");
  await field("Peak Input").fill("2");
  await field("Peak Cached input").fill("0.04");
  await field("Peak Output").fill("8");
  const hours = field("Peak hours (Beijing time, whole hours)");
  await expect(hours).toHaveValue("9-12, 14-18");
  await hours.fill("9-25");
  await save.click();
  await expect(hours).toBeVisible();
  await hours.fill("8-2");
  await page.getByRole("switch", { name: "Monday to Friday only" }).click();
  await save.click();
  await expect(page.getByText("Custom · org/new-model")).toBeVisible();
  await expect(page.getByText("every day, 8-2 (Beijing time)")).toBeVisible();

  // The saved price comes back into the editor unchanged.
  await page.getByRole("button", { name: "Edit org/new-model" }).click();
  await expect(hours).toHaveValue("8-2");
  await expect(field("Peak Cached input")).toHaveValue("0.04");
  await page.getByRole("switch", { name: "Separate peak price" }).click();
  await save.click();
  await expect(page.getByText("every day, 8-2")).toHaveCount(0);
});

test("the history list shows each entry's total until its buttons appear", async ({
  page,
}) => {
  await open(page, "view=history");
  const total = page.getByText("¥0.004051", { exact: true });
  await expect(total).toBeVisible();
  await expect(
    page.getByText("At least ¥0.0004", { exact: true }),
  ).toBeVisible();
  await expect(page.getByText("Unknown", { exact: true })).toBeVisible();
  await expect(page.getByText("¥0.00", { exact: true })).toBeVisible();
  // The fifth entry predates billing and shows nothing.
  await expect(page.getByText(/¥|Unknown/)).toHaveCount(4);

  await page.getByText("今天下午三点开会。").hover();
  await expect(total).toHaveCSS("opacity", "0");
  await page.getByRole("button", { name: "Details" }).first().click();
  await expect(page.getByRole("dialog")).toBeVisible();
});

test("usage page sums the cost and counts calls without one", async ({
  page,
}) => {
  await open(page, "view=usage");
  const body = page.locator("body");
  await expect(body).toContainText("This week¥0.0028");
  await expect(body).toContainText("All time¥1.205Incomplete");
  await expect(body).toContainText("Calls without a cost1");
  await expect(body).toContainText("450 ms on average");
  await expect(body).toContainText("1 without a cost, no price was set");

  await open(page, "view=usage&scenario=empty");
  await expect(body).toContainText("No calls recorded yet");
});
