import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { applyColorScheme, readCachedColorScheme } from "./desktopWindow";
import "./styles.css";
import { installDiagnostics } from "./diagnostics";

const stopDiagnostics = installDiagnostics();
if (import.meta.hot) import.meta.hot.dispose(stopDiagnostics);
applyColorScheme(readCachedColorScheme());

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
