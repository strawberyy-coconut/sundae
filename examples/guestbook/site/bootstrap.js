import init from "./guestbook.js";

try {
  await init();
} catch (error) {
  document.body.textContent = `Guestbook failed to start: ${error}`;
  console.error(error);
}
