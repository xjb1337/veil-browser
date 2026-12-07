import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import "./index.css";

const strictEnabled =
  (import.meta as unknown as { env?: Record<string, string | undefined> }).env
    ?.VITE_STRICT_MODE === "true";

const rootEl = document.getElementById("root")!;
const appNode = strictEnabled ? (
  <StrictMode>
    <App />
  </StrictMode>
) : (
  <App />
);

createRoot(rootEl).render(appNode);
