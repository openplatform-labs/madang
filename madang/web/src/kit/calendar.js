// Where the days of a schedule stand. A day is a number, counted in UTC, so that no time zone moves a bar.

const DAY = 86400000;

/** '2026-12-24' as a number of days, or undefined. */
export function dayNumber(text) {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(text ?? '')) return undefined;
  const time = Date.parse(text + 'T00:00:00Z');
  return Number.isNaN(time) ? undefined : time / DAY;
}

const parts = day => {
  const date = new Date(day * DAY);
  return {year: date.getUTCFullYear(), month: date.getUTCMonth() + 1, date: date.getUTCDate(), weekday: date.getUTCDay()};
};

/** Pixels for one day at least. */
export const SCALES = {day: 26, week: 9, month: 3};

/** What fits a period: every day for some weeks, weeks for some months, and months for years. */
export function scaleFor(days) {
  return days <= 45 ? 'day' : days <= 270 ? 'week' : 'month';
}

/** The first and the last day to draw, with some room on both sides. */
export function frame(from, until, scale) {
  const room = {day: 1, week: 5, month: 12}[scale];
  return {first: from - room, last: until + room * 2};
}

/** The days that are off by the week. */
export function weekends(first, last) {
  const found = [];
  for (let day = first; day <= last; day++) if ([0, 6].includes(parts(day).weekday)) found.push(day);
  return found;
}

/** Two lines of names: months with the year where it is new, and days or the Mondays below them. By months, years and months. */
export function headings(first, last, scale) {
  const upper = [], lower = [];
  for (let day = first; day <= last; day++) {
    const {year, month, date, weekday} = parts(day);
    if (scale === 'month') {
      if (day === first || (month === 1 && date === 1)) upper.push({day, text: `${year}년`});
      if (day === first || date === 1) lower.push({day, text: `${month}월`});
      continue;
    }
    if (day === first || date === 1) upper.push({day, text: `${year}년 ${month}월`});
    if (scale === 'day' || weekday === 1) lower.push({day, text: String(date)});
  }
  return {upper: spread(upper, last), lower: spread(lower, last)};
}

/** Each name with the days that it has for itself. */
function spread(names, last) {
  return names.map((name, i) => ({...name, days: (names[i + 1]?.day ?? last + 1) - name.day}));
}

/** The way from the end of one bar to the start of another. If there is no room between them, it goes around. */
export function linkPath(x1, y1, x2, y2, row) {
  const step = 6;
  if (x2 >= x1 + step * 2) return `M${x1} ${y1}H${x1 + step}V${y2}H${x2}`;
  const between = y2 > y1 ? y2 - row / 2 : y2 + row / 2;
  return `M${x1} ${y1}H${x1 + step}V${between}H${x2 - step}V${y2}H${x2}`;
}
