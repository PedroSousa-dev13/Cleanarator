import { memo } from "react";

export const Wave = memo(function Wave() {
  return (
    <svg
      aria-hidden="true"
      className="wave"
      viewBox="0 0 760 250"
      preserveAspectRatio="none"
    >
      <defs>
        <linearGradient id="wave">
          <stop stopColor="#00ab96" stopOpacity="0" />
          <stop offset=".35" stopColor="#00edb9" stopOpacity=".42" />
          <stop offset=".74" stopColor="#65ffdb" />
          <stop offset="1" stopColor="#13ccc7" />
        </linearGradient>
        <filter id="glow" x="-50%" y="-100%" width="200%" height="300%">
          <feGaussianBlur stdDeviation="7" />
        </filter>
        <path id="star" d="M0 -10Q.8 -1 8 0Q1 1 0 10Q-1 1 -8 0Q-.8 -1 0 -10" />
      </defs>
      <g fill="none" stroke="url(#wave)">
        {Array.from({ length: 44 }, (_, i) => (
          <path
            key={i}
            opacity=".25"
            strokeWidth=".65"
            d={`M0 ${126 + i * 3} C260 ${276 - i * 5},340 ${8 + i * 5},502 ${142 + i * 2} S700 ${61 + i * 5},820 ${99 + i * 4}`}
          />
        ))}
        {Array.from({ length: 66 }, (_, i) => {
          const t = i / 65;
          const d = `M0 ${194 + 92 * t} C168 ${42 + 186 * t} 290 ${299 - 195 * t} 445 ${150 + 72 * t} S620 ${-35 + 285 * t} 835 ${124 - 120 * t}`;
          return (
            <g key={i}>
              <path
                d={d}
                opacity={0.92 - 0.66 * t}
                strokeWidth={i % 9 === 0 ? 1.3 : 0.8}
              />
              {i % 12 === 0 && (
                <path d={d} opacity=".4" strokeWidth="8" filter="url(#glow)" />
              )}
            </g>
          );
        })}
      </g>
      <g fill="#7effdf">
        {Array.from({ length: 189 }, (_, i) => (
          <circle
            key={i}
            cx={115 + ((i * 2137) % 651)}
            cy={Math.sin(i * 31) * 122 + 125}
            opacity={0.13 + (i % 5) * 0.13}
            r={i % 7 === 0 ? 1.65 : 0.86}
          />
        ))}
        {[
          [346, 80, 1],
          [468, 119, 0.6],
          [571, 46, 1.25],
          [645, 166, 0.9],
          [724, 58, 0.5],
          [264, 196, 0.5],
        ].map(([x, y, s]) => (
          <g key={x} transform={`translate(${x} ${y}) scale(${s})`}>
            <circle r="9" filter="url(#glow)" />
            <use href="#star" fill="#cefff2" />
          </g>
        ))}
      </g>
    </svg>
  );
});
