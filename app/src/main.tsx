import React from "react";
import ReactDOM from "react-dom/client";
import "./relevo";
import App from "./App";
import { aplicarTamanho, tamanhoAtual } from "./tamanho";

aplicarTamanho(tamanhoAtual());

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
