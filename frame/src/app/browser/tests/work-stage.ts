/**
 * Loads the Work page module (mocked by the calling test file) while the file
 * starts, before any test runs.
 *
 * Shell imports the Work page lazily, so without this the first switch to Work
 * fetches the mocked module. If that happens near the end of the file, the
 * file is torn down while the browser provider is still resolving the mock
 * factory: Playwright drops the provider's routes, its server continues the
 * paused request on its own, and the provider's late `route.fulfill` then fails
 * with "Route is already handled!" as an unhandled rejection that ends the
 * whole run. Loaded here, the module is fulfilled at once and every later
 * switch to Work finds it in the module cache without a request.
 */
export async function preloadWorkStage(): Promise<void> {
  await import("../WorkWorkspace.svelte");
}
