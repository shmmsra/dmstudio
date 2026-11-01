import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { applyColorScheme, readCachedColorScheme } from "./desktopWindow";
import "./styles.css";

applyColorScheme(readCachedColorScheme());

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
