import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { applySystemTheme, detectSystemTheme } from "./lib/systemTheme";
import "./styles/theme.css";

applySystemTheme(detectSystemTheme());

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
