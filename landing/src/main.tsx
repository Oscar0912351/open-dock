import { createRoot } from "react-dom/client";
import "@fontsource-variable/inter";
import "@fontsource-variable/inter-tight";
import "@fontsource/jetbrains-mono/500.css";
import "./styles/widgets.css";
import "./styles/screen.css";
import "./styles/site.css";
import App from "./App";

createRoot(document.getElementById("root")!).render(<App />);
