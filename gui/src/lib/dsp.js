// Лёгкая JS-копия формул из dsp/biquad.rs, только чтобы рисовать кривую без обращения к бэкенду.
export const F_MIN = 20, F_MAX = 20000, SR = 48000;

export const defaultBands = () =>
  [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000].map((freq, i, a) => ({
    type: i === 0 ? 'lowshelf' : i === a.length - 1 ? 'highshelf' : 'peak',
    freq, gain: 0, q: i === 0 || i === a.length - 1 ? 0.707 : 1, on: true,
  }));

function coeffs({ type, freq, gain, q }) {
  const A = 10 ** (gain / 40), w = (2 * Math.PI * freq) / SR;
  const c = Math.cos(w), al = Math.sin(w) / (2 * q), be = 2 * Math.sqrt(A) * al;
  let b0, b1, b2, a0, a1, a2;
  if (type === 'peak') {
    [b0, b1, b2, a0, a1, a2] = [1 + al * A, -2 * c, 1 - al * A, 1 + al / A, -2 * c, 1 - al / A];
  } else if (type === 'lowshelf') {
    b0 = A * (A + 1 - (A - 1) * c + be); b1 = 2 * A * (A - 1 - (A + 1) * c); b2 = A * (A + 1 - (A - 1) * c - be);
    a0 = A + 1 + (A - 1) * c + be; a1 = -2 * (A - 1 + (A + 1) * c); a2 = A + 1 + (A - 1) * c - be;
  } else {
    b0 = A * (A + 1 + (A - 1) * c + be); b1 = -2 * A * (A - 1 + (A + 1) * c); b2 = A * (A + 1 + (A - 1) * c - be);
    a0 = A + 1 - (A - 1) * c + be; a1 = 2 * (A - 1 - (A + 1) * c); a2 = A + 1 - (A - 1) * c - be;
  }
  return [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0];
}

const mag = (k, f) => {
  const w = (2 * Math.PI * f) / SR, c1 = Math.cos(w), s1 = Math.sin(w), c2 = Math.cos(2 * w), s2 = Math.sin(2 * w);
  const nr = k[0] + k[1] * c1 + k[2] * c2, ni = -(k[1] * s1 + k[2] * s2);
  const dr = 1 + k[3] * c1 + k[4] * c2, di = -(k[3] * s1 + k[4] * s2);
  return 10 * Math.log10((nr * nr + ni * ni) / (dr * dr + di * di));
};

export const bandCoeffs = (bands) => bands.filter((b) => b.on && Math.abs(b.gain) > 0.01).map(coeffs);
export const totalDb = (cs, f) => cs.reduce((s, k) => s + mag(k, f), 0);
