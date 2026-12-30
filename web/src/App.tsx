import { Navigate, NavLink, Route, Routes } from "react-router";

import { Benchmarks } from "./pages/Benchmarks";
import { Detail } from "./pages/Detail";
import { Overview } from "./pages/Overview";
import { Quality } from "./pages/Quality";
import { Recommendations } from "./pages/Recommendations";
import { Shows } from "./pages/Shows";
import { Translations } from "./pages/Translations";
import { useTheme } from "./theme";

const NAV = [
  ["/", "Overview"],
  ["/translations", "Translations"],
  ["/quality", "Quality"],
  ["/shows", "Shows"],
  ["/benchmarks", "Benchmarks"],
  ["/recommendations", "Tips"],
] as const;

export function App() {
  const [theme, toggleTheme] = useTheme();
  return (
    <>
      <header className="top">
        <div className="top-inner">
          <span className="brand">Subtitles</span>
          <nav>
            {NAV.map(([to, label]) => (
              <NavLink key={to} to={to} end={to === "/"}>
                {label}
              </NavLink>
            ))}
          </nav>
          <button className="theme-toggle" onClick={toggleTheme} aria-label="Switch colour theme">
            {theme === "dark" ? "Light" : "Dark"}
          </button>
        </div>
      </header>
      <main>
        <Routes>
          <Route path="/" element={<Overview />} />
          <Route path="/translations" element={<Translations />} />
          <Route path="/translations/:id" element={<Detail />} />
          <Route path="/quality" element={<Quality />} />
          <Route path="/checks" element={<Navigate to="/quality" replace />} />
          <Route path="/shows" element={<Shows />} />
          <Route path="/benchmarks" element={<Benchmarks />} />
          <Route path="/recommendations" element={<Recommendations />} />
          <Route path="*" element={<p className="muted">Page not found.</p>} />
        </Routes>
      </main>
    </>
  );
}
