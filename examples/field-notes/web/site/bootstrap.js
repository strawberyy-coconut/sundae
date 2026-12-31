import init from "./field-notes-web.js";

try {
  await init();
} catch (error) {
  document.body.textContent = `Field Notes failed to start: ${error}`;
  console.error(error);
}
