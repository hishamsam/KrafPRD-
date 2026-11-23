import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { BrowserRouter } from "react-router-dom";
import { App } from "./App";
import { ByomProvider } from "./lib/byom";
import { I18nProvider } from "./lib/i18n";
import { ToastProvider } from "./lib/toast";
import "./styles/index.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <BrowserRouter>
      <I18nProvider>
        <ByomProvider>
          <ToastProvider>
            <App />
          </ToastProvider>
        </ByomProvider>
      </I18nProvider>
    </BrowserRouter>
  </StrictMode>,
);
