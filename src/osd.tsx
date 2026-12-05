import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { OsdToast } from "./components/OsdToast";
import "./index.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <OsdToast />
  </StrictMode>,
);
