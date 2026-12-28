import { WeatherSprite } from "../../src/shared/icons/WeatherSprite";
import { Ending, Faq } from "./sections/Faq";
import { Film } from "./sections/Film";
import { da } from "./shared/i18n/da";

export default function App() {
  return (
    <div className="site" id="top">
      <WeatherSprite />
      <a className="skip" href="#indhold">{da.skip}</a>
      <main>
        <Film />
        <div id="indhold" tabIndex={-1}>
          <Faq />
        </div>
      </main>
      <Ending />
    </div>
  );
}
