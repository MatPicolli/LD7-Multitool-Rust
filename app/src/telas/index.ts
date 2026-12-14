// Onde cada módulo pluga a tela e a seção de Ajustes. Arquivo comum: os módulos não editam.
import type { ComponentType } from "react";
import type { ModuloComDados } from "../modulos";
import type { PropsAjustes, PropsTela } from "../comum";
import EnviarNotas from "./enviar-notas";
import EnviarNotasAjustes from "./enviar-notas/Ajustes";
import Boletos from "./boletos";
import BoletosAjustes from "./boletos/Ajustes";
import Clientes from "./clientes";
import ClientesAjustes from "./clientes/Ajustes";
import Despesas from "./despesas";
import DespesasAjustes from "./despesas/Ajustes";
import NotasCompra from "./notas-compra";
import NotasCompraAjustes from "./notas-compra/Ajustes";
import Comissoes from "./comissoes";
import ComissoesAjustes from "./comissoes/Ajustes";

export const TELAS: Record<ModuloComDados, { Tela: ComponentType<PropsTela>; Ajustes: ComponentType<PropsAjustes> }> = {
  "enviar-notas": { Tela: EnviarNotas, Ajustes: EnviarNotasAjustes },
  boletos: { Tela: Boletos, Ajustes: BoletosAjustes },
  clientes: { Tela: Clientes, Ajustes: ClientesAjustes },
  despesas: { Tela: Despesas, Ajustes: DespesasAjustes },
  "notas-compra": { Tela: NotasCompra, Ajustes: NotasCompraAjustes },
  comissoes: { Tela: Comissoes, Ajustes: ComissoesAjustes },
};
