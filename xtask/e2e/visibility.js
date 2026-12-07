// For `xtask e2e capture`: logs each change of the page's visibility, so
// the scenario can check that the app's tab is hidden while another tab
// is in front.  Served by `xtask serve --inject`, so it runs before the app.
document.addEventListener("visibilitychange", () => {
  console.log(`e2e: visibility ${document.visibilityState}`);
});
