import {define} from '../kit/element.js';
import {ActionBar, ActionButton} from './actions.js';
import {AppShell} from './app-shell.js';
import {Board} from './board.js';
import {Chart} from './chart.js';
import {DataTable} from './data-table.js';
import {Dialog} from './dialog.js';
import {Field} from './field.js';
import {FilterBar} from './filter-bar.js';
import {FlowStrip} from './flow-strip.js';
import {InputField} from './input-field.js';
import {Section, Split} from './layout.js';
import {LineItems} from './line-items.js';
import {LoginCard} from './login-card.js';
import {Badge, Notice} from './notice.js';
import {PageHeader} from './page-header.js';
import {PeriodBar} from './period-bar.js';
import {RecordPicker} from './record-picker.js';
import {StageTrack} from './stage-track.js';
import {StatTile} from './stat-tile.js';
import {Timeline} from './timeline.js';
import {Totals} from './totals.js';
import {WorkQueue} from './work-queue.js';

/** Catalog component name to element class. */
export const ELEMENTS = {
  ActionBar, ActionButton, AppShell, Badge, Board, Chart, DataTable, Dialog, Field, FilterBar, FlowStrip, InputField,
  LineItems, LoginCard, Notice, PageHeader, PeriodBar, RecordPicker, Section, Split, StageTrack, StatTile, Timeline, Totals,
  WorkQueue,
};
define(Object.values(ELEMENTS));
