import Navbar from "./components/Navbar";
import HeroSection from "./components/HeroSection";
import GlassStudio from "./components/GlassStudio";
import ControlCenterShowcase from "./components/ControlCenterShowcase";
import ArchitectureLedger from "./components/ArchitectureLedger";
import WidgetsAndPrivacy from "./components/WidgetsAndPrivacy";
import DownloadFooter from "./components/DownloadFooter";
import { useLatestRelease } from "./hooks/useLatestRelease";
import { useReveal } from "./hooks/useReveal";

export default function App() {
  const release = useLatestRelease();
  useReveal();

  return (
    <>
      <Navbar release={release} />
      <main>
        <HeroSection release={release} />
        <GlassStudio />
        <ControlCenterShowcase />
        <ArchitectureLedger />
        <WidgetsAndPrivacy />
        <DownloadFooter release={release} />
      </main>
    </>
  );
}
