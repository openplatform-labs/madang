import assert from 'node:assert/strict';
import { test } from 'node:test';
import {frames,openMadang,searchInput} from './madang-browser.mjs';
import {listData} from '../mock/screens.mjs';

const orderRows = 'madang-table tbody tr[data-id]';

// Read the actual interactive elements inside Carbon's shadow roots. The host can
// have the expected height while its slotted buttons spill out below it.
function toolbarGeometry() {
  const toolbar = document.querySelector('.filters');
  const search = toolbar.querySelector('.m-search').shadowRoot.querySelector('input');
  const clear = toolbar.querySelector('[data-clear]');
  const tabs = [...toolbar.querySelectorAll('[data-view]')].map(item => item.shadowRoot.querySelector('button'));
  const controls = [search, clear, toolbar.querySelector('.group-select'), ...tabs, ...toolbar.querySelectorAll('[data-facet]')];
  const range = document.createRange();
  range.selectNodeContents(clear);
  const middle = rect => (rect.top + rect.bottom) / 2;
  return {
    toolbar: toolbar.getBoundingClientRect().toJSON(),
    tableTop: document.querySelector('.table-scroll').getBoundingClientRect().top,
    tabs: tabs.map(button => button.getBoundingClientRect().toJSON()),
    controls: controls.map(element => ({
      name: element.textContent.trim() || element.getAttribute('placeholder'),
      ...element.getBoundingClientRect().toJSON(),
    })),
    clearOffset: middle(range.getBoundingClientRect()) - middle(search.getBoundingClientRect()),
  };
}

function searchContrast() {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 1;
  const paint = canvas.getContext('2d');
  const rgba = color => {
    paint.clearRect(0,0,1,1);
    paint.fillStyle = color;
    paint.fillRect(0,0,1,1);
    return [...paint.getImageData(0,0,1,1).data].map(value => value / 255);
  };
  const over = (foreground, background, opacity = 1) => {
    const alpha = foreground[3] * opacity;
    return background.slice(0,3).map((channel,i) => alpha * foreground[i] + (1 - alpha) * channel);
  };
  const light = rgb => rgb.reduce((sum, value, i) =>
    sum + [0.2126, 0.7152, 0.0722][i] * (value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4), 0);
  const ratio = (foreground, background, opacity) => {
    const [low,high] = [light(over(foreground,background,opacity)),light(background.slice(0,3))].sort((a,b) => a-b);
    return (high + 0.05) / (low + 0.05);
  };
  const opacity = element => {
    let result = 1;
    for (let node = element; node; node = node.parentElement ?? node.getRootNode().host) {
      result *= Number(getComputedStyle(node).opacity);
    }
    return result;
  };
  return [...document.querySelectorAll('.command cds-ng-search, .filter-top cds-ng-search')].map(host => {
    const input = host.shadowRoot.querySelector('input');
    const icon = host.shadowRoot.querySelector('[part="search-icon"]');
    const field = getComputedStyle(input);
    const placeholder = getComputedStyle(input,'::placeholder');
    const base = rgba(field.backgroundColor);
    // Carbon paints the field with its first gradient and the border with its second.
    // Read the first gradient as well as background-color so a light painted fill cannot pass.
    const firstGradient = field.backgroundImage.match(/^linear-gradient\((?:[^()]|\([^()]*\))*\)/)?.[0];
    const stops = firstGradient?.match(/(?:rgba?|oklch|color)\([^)]*\)/g) ?? [];
    const backgrounds = stops.length ? stops.map(color => [...over(rgba(color),base),1]) : [base];
    const paths = [...icon.querySelectorAll('path')].filter(path => getComputedStyle(path).fill !== 'none');
    const iconRatios = paths.flatMap(path => {
      const style = getComputedStyle(path);
      return backgrounds.map(background => ratio(rgba(style.fill),background,opacity(path) * Number(style.fillOpacity)));
    });
    return {
      name: input.placeholder,
      background: field.backgroundColor,
      paintedStops: stops,
      color: placeholder.color,
      placeholderOpacity: Number(placeholder.opacity),
      fieldOpacity: opacity(input),
      opaque: base[3] === 1,
      knownFill: field.backgroundImage === 'none' || stops.length > 0,
      placeholderRatio: Math.min(...backgrounds.map(background =>
        ratio(rgba(placeholder.color),background,Number(placeholder.opacity)))),
      iconRatio: iconRatios.length ? Math.min(...iconRatios) : null,
    };
  });
}

test('strict Carbon order list with existing A2UI fixtures', { timeout: 65000 }, async t => {
  let failQuery = false;
  let thirteen = true;
  const statusLabels = {
    neutral: '출고 전', info: '출고 준비', good: '출고 완료', warn: '오늘', bad: '3일 지남',
  };
  const {page, app, requests, clean} = await openMadang(t,{location:'list/sale.order',login:false,setup(app){
    const handle=app.handle.bind(app);
    app.replyForTest=action=>{
      if(failQuery && action?.name==='list.query') {
        failQuery=false;
        return 400;
      }
    };
    app.handle=body=>{
      const replies=handle(body);
      const action=body.messages[0]?.action;
      if(thirteen && action?.name==='nav.open' && action.context.location==='list/sale.order'){
        const surface=replies.find(item=>item.createSurface?.surfaceId==='main')?.createSurface;
        const filter=surface?.components.find(item=>item.component==='FilterBar');
        if(filter) filter.views=['table','board','chart'];
        const model=surface?.dataModel;
        if(model?.rows){
          model.rows=model.rows.slice(0,13);
          model.total=model.rows.length;
          Object.entries(statusLabels).forEach(([tone,text],index)=>{
            model.rows[index].cells.state={tone,text};
          });
        }
      }
      return replies;
    };
  }});
  const messages=()=>requests.flatMap(body=>body.messages).flatMap(item=>item.action?[item.action]:[]);
  assert.ok(await page.js(`(() => {
    const button = document.querySelector('madang-login .login-submit');
    const range = document.createRange();
    range.selectNodeContents(button.querySelector('span'));
    const label = range.getBoundingClientRect();
    const box = button.getBoundingClientRect();
    return label.width > 0 && box.height >= 48 && label.left > box.left &&
      label.right < box.right && label.top > box.top && label.bottom < box.bottom;
  })()`), 'login label and padding fit in the primary button');
  await page.click('#login');
  await page.type('admin');
  await page.click('#password');
  await page.type('madang');
  await page.key('Enter');
  await page.wait(`document.querySelectorAll('${orderRows}').length === 13`);
  assert.equal(await page.js("document.querySelector('madang-table .totals-row').getBoundingClientRect().bottom <= 900"), true);
  const shapes = `[...document.querySelectorAll('madang-table tbody cds-ng-shape-indicator')].slice(0,5)`;
  await page.wait(`${shapes}.length === 5 && ${shapes}.every(item => item.shadowRoot?.querySelector('svg'))`);
  for (const scheme of ['light','dark']) {
    await page.scheme(scheme);
    const indicators = await page.js(`${shapes}.map(item => ({
      tone: item.dataset.tone,
      text: item.shadowRoot.textContent.trim(),
      shape: [...item.shadowRoot.querySelectorAll('svg :is(path,polygon,circle,rect,line,ellipse,polyline)')]
        .map(part => part.outerHTML).join(''),
      fill: [...item.shadowRoot.querySelectorAll('svg :is(path,polygon,circle,rect,line,ellipse,polyline)')]
        .map(part => getComputedStyle(part).fill).join(','),
    }))`);
    for (const {tone,text,shape,fill} of indicators) {
      assert.match(text,new RegExp(statusLabels[tone]),scheme + ' indicator has its visible label');
      assert.ok(shape && fill,scheme + ' indicator has rendered geometry and fill');
    }
    assert.equal(new Set(indicators.map(item => item.tone)).size,5);
    assert.equal(new Set(indicators.map(item => item.shape)).size,5,scheme + ' tones differ in shape alone');
    assert.equal(new Set(indicators.map(item => item.fill)).size,5,scheme + ' tones differ in computed fill');
  }
  for (const scheme of ['light','dark']) {
    await page.scheme(scheme);
    for (const width of [1440,1024,768,390]) {
      await page.size(width,900);
      await page.wait(`document.querySelectorAll('.filters [data-view]').length === 3 &&
        [...document.querySelectorAll('.filters [data-view]')].every(tab => tab.shadowRoot?.querySelector('button')) &&
        [...document.querySelectorAll('.command cds-ng-search, .filter-top cds-ng-search')]
          .every(search => search.shadowRoot?.querySelector('[part="search-icon"]'))`);
      const context = `${scheme} at ${width}px`;
      const {toolbar, tableTop, tabs, controls, clearOffset} = await page.js(`(${toolbarGeometry})()`);
      assert.equal(tabs.length,3,context);
      assert.ok(tabs.every(tab => tab.width > 0 && Math.abs(tab.top - tabs[0].top) <= 0.5),
        `${context}: the three switcher buttons share a row`);
      assert.ok(Math.abs(clearOffset) <= 2, `${context}: clear text is centered on the search field (${clearOffset}px)`);
      assert.ok(Math.max(toolbar.bottom,...controls.map(control => control.bottom)) <= tableTop + 0.5,
        `${context}: the entire toolbar ends before the table`);
      for (const [i, first] of controls.entries()) {
        assert.ok(first.left >= toolbar.left - 0.5 && first.right <= toolbar.right + 0.5,
          `${context}: ${first.name} fits in the toolbar`);
        for (const second of controls.slice(i + 1)) {
          const overlapX = Math.min(first.right,second.right) - Math.max(first.left,second.left);
          const overlapY = Math.min(first.bottom,second.bottom) - Math.max(first.top,second.top);
          // The border shared by adjacent chips is one pixel wide.
          assert.ok(overlapX <= 1 || overlapY <= 0.5, `${context}: ${first.name} overlaps ${second.name}`);
        }
      }
      const searches = await page.js(`(${searchContrast})()`);
      assert.equal(searches.length,2,context);
      for (const measured of searches) {
        assert.ok(measured.opaque && measured.knownFill && measured.fieldOpacity === 1 &&
          measured.placeholderRatio >= 4.5 && measured.iconRatio >= 4.5,
        `${context}: measured search contrast ${JSON.stringify(measured)}`);
      }
    }
  }
  await page.size(1440,900);
  await page.scheme('light');
  assert.ok(await page.js(`(() => {
    const row = document.querySelector('madang-table .totals-row');
    const cells = [...row.cells];
    const edges = cells.map(cell => cell.getBoundingClientRect());
    const table = row.closest('table').getBoundingClientRect();
    const bottomBorders = cells.map(cell => {
      const style = getComputedStyle(cell);
      return [style.borderBottomWidth,style.borderBottomStyle,style.borderBottomColor].join(' ');
    });
    return cells[0].colSpan > 1 && bottomBorders[0].startsWith('1px solid ') &&
      bottomBorders.every(border => border === bottomBorders[0]) &&
      Math.abs(edges[0].left - table.left) <= 1 && Math.abs(edges.at(-1).right - table.right) <= 1 &&
      edges.slice(1).every((edge,i) => Math.abs(edge.left - edges[i].right) <= 1);
  })()`), 'the sum label and every sum cell have one uninterrupted bottom border');
  thirteen = false;
  await page.js("document.querySelector('.rail a[href=\"#/list/sale.order\"]').click()");
  await page.wait(`document.querySelectorAll('${orderRows}').length === 20`);

  const latest = name => messages().filter(action => action.name === name).at(-1)?.context;
  const pageIds = `[...document.querySelectorAll('${orderRows}')].map(row=>row.dataset.id)`;
  const waitForResult = async query => {
    const ids = listData(app.data,query).rows.map(row=>row.id);
    await page.wait(`JSON.stringify(${pageIds}) === ${JSON.stringify(JSON.stringify(ids))}`);
    return ids;
  };
  const sorted = {q:'',facets:[],group:'',sort:'total asc',offset:0,open:[]};
  const edges=await page.js(`(()=>{
    const head=document.querySelector('[data-sort=total] span');
    const amount=document.querySelector('tr[data-id] [data-field=total]');
    const range=document.createRange(); range.selectNodeContents(amount);
    return [head.getBoundingClientRect().right,range.getBoundingClientRect().right];
  })()`);
  assert.ok(Math.abs(edges[0]-edges[1])<1.5,edges.join());
  await page.click('[data-sort="total"]');
  await page.wait("document.querySelector('[data-sort=total]').closest('th').ariaSort === 'ascending'");
  await waitForResult(sorted);
  assert.deepEqual(latest('list.query'),{list:'sale.order',view:'table',...sorted});
  await page.click('[data-sort=total]');
  sorted.sort='total desc';
  await waitForResult(sorted);
  await page.wait("document.querySelector('[data-sort=total]').closest('th').ariaSort==='descending'");
  await page.click('[data-page=next]');
  await page.wait("document.querySelector('.pager span').textContent.includes('21–40')");
  await waitForResult({...sorted,offset:20});
  assert.deepEqual(latest('list.query'),{list:'sale.order',view:'table',...sorted,offset:20});
  assert.match(await page.js("document.querySelector('.pager [role=status]').textContent"),/21–40 \/ 57건/);
  await page.click('[data-facet=quote]');
  const ids=await waitForResult({...sorted,facets:['quote']});
  // Wait for the host's focus and scroll restoration before using pointer coordinates.
  await frames(page);
  const picked = `[...document.querySelectorAll('madang-table tr[aria-selected=true]')].map(row=>row.dataset.id)`;
  await page.click(`tr[data-id="${ids[0]}"] label`);
  await page.wait(`${picked}.length === 1 && ${picked}[0] === ${JSON.stringify(ids[0])}`);
  await page.click(`tr[data-id="${ids[3]}"] label`,8);
  await page.wait(`JSON.stringify(${picked}) === ${JSON.stringify(JSON.stringify(ids.slice(0,4)))}`);
  assert.deepEqual(await page.js(picked),ids.slice(0,4));
  app.record_action = () => [app.notice('good','4건을 처리했습니다.')];
  await page.click('.batch madang-action button.madang-button');
  await page.wait("document.querySelector('.shell-notice')?.textContent.includes('4건')");
  assert.deepEqual(latest('record.action').ids,ids.slice(0,4));

  await page.click('[data-clear]');
  await waitForResult(sorted);
  await page.js(`${searchInput('.filter-top')}.focus()`);
  const prior = messages().filter(action => action.name === 'list.query').length;
  for(const character of ['누','리','테']) await page.type(character);
  assert.equal(messages().filter(action => action.name === 'list.query').length,prior);
  await page.wait(`document.querySelectorAll('${orderRows}').length === 8`);
  assert.equal(latest('list.query').q,'누리테');
  assert.equal(await page.js("document.activeElement.matches('madang-filter cds-ng-search')"),true);
  await page.click('[data-clear]');
  await waitForResult(sorted);
  await page.click('[data-facet=quote]');
  await page.wait("document.querySelector('[data-facet=quote]').ariaPressed === 'true'");
  await waitForResult({...sorted,facets:['quote']});
  assert.deepEqual(latest('list.query').facets,['quote']);
  await page.js(`${searchInput('.filter-top')}.focus()`);
  await page.type('zzz');
  await page.key('Enter');
  await page.wait("document.querySelector('madang-table .empty')?.textContent.includes('새 견적')");
  await page.click('[data-clear]');
  await waitForResult(sorted);

  await page.js(`const pick = document.querySelector('select[data-group]'); pick.value='owner'; pick.dispatchEvent(new Event('change',{bubbles:true}));`);
  await page.wait("document.querySelector('tr.group-row')");
  assert.equal(await page.js(`${pageIds}.length`),0);
  await page.click('button[data-group="김서연"]');
  await page.wait(`document.querySelectorAll('${orderRows}').length === 19`);
  assert.deepEqual(latest('list.query').open,['김서연']);
  assert.ok(await page.js(`Math.abs(document.querySelector('.group-row td:last-child').getBoundingClientRect().right-
    document.querySelector('tr[data-id] td:last-child').getBoundingClientRect().right)<1`));
  await page.click('button[data-group="김서연"]');
  await page.wait(`document.querySelectorAll('${orderRows}').length === 0`);
  await page.js(`{const pick = document.querySelector('select[data-group]'); pick.value=''; pick.dispatchEvent(new Event('change',{bubbles:true}));}`);
  await page.wait(`document.querySelectorAll('${orderRows}').length === 20`);

  failQuery = true;
  await page.click('[data-sort=partner]');
  await page.wait("document.querySelector('madang-table .failure')");
  await page.click('madang-table .failure button');
  await page.wait(`!document.querySelector('madang-table .failure') && ${pageIds}.length===20`);
  assert.equal(latest('list.query').sort,'partner asc');
  assert.deepEqual(requests.slice(-2).map(body => body.messages[0].action.context),[latest('list.query'),latest('list.query')]);

  for (const scheme of ['light','dark']) {
    await page.scheme(scheme);
    await page.size(390,844);
    assert.ok(await page.js("document.documentElement.scrollWidth <= innerWidth"));
    assert.ok(await page.js(`(() => {
      const row = document.querySelector('${orderRows}');
      const label = row.querySelector('label.cds--checkbox-label');
      const box = getComputedStyle(label, '::before');
      const check = label.getBoundingClientRect();
      const number = row.querySelector('.record-link').getBoundingClientRect();
      return parseFloat(box.width) > 0 && check.width >= parseFloat(box.width) &&
        number.left - check.right >= 8;
    })()`), scheme + ' phone order number is separated from the checkbox');
    assert.ok(await page.js(`(() => {
      const panel=document.querySelector('.table-scroll');
      const lastVisible=panel.querySelector('tr[data-id] [data-field=total]');
      return panel.scrollWidth <= panel.clientWidth && lastVisible.getClientRects().length > 0;
    })()`));
  }
  await page.size(1440,900);
  await page.js(`document.querySelector('${orderRows}[tabindex="0"]').focus()`);
  await page.key('ArrowDown');
  const active = await page.js('document.activeElement.dataset.id');
  await page.key('Enter');
  await page.wait("document.querySelector('madang-lines tbody tr[data-row]')");
  assert.equal(latest('list.open').id,active);
  await clean(/Failed to load resource/);
});

test('table: the box to select a row stands beside its first word', async t => {
  const {page,clean}=await openMadang(t,{location:'list/sale.order'});
  await page.wait("document.querySelector('tr[data-id] .record-link')");
  const gap=await page.js(`(()=>{
    const row=document.querySelector('tr[data-id]');
    const check=getComputedStyle(row.querySelector('.cds--checkbox-label'),'::before');
    const label=row.querySelector('.cds--checkbox-label').getBoundingClientRect();
    const word=row.querySelector('.record-link').getBoundingClientRect();
    return Math.abs(label.top+parseFloat(check.top)+parseFloat(check.height)/2-(word.top+word.bottom)/2);
  })()`);
  assert.ok(gap<=2,String(gap));
  await clean();
});

test('table: keyboard moves, selects a range, opens', async t => {
  const s=await openMadang(t,{location:'list/sale.order'});
  const {page}=s;
  await page.wait(`document.querySelector('${orderRows}[tabindex="0"]')`);
  await page.js(`document.querySelector('${orderRows}[tabindex="0"]').focus()`);
  await page.key('ArrowDown');
  await page.key(' ');
  await page.key('ArrowDown',8);
  await page.key('ArrowDown',8);
  await frames(page);
  const picked=await page.js("[...document.querySelectorAll('tr[aria-selected=true]')].map(row=>row.dataset.id)");
  assert.equal(picked.length,3,JSON.stringify(picked));
  assert.match(await page.js("document.querySelector('.batch [role=status]').textContent"),/3개 고름/);
  await page.key('End');
  assert.ok(await page.js(`document.activeElement===[...document.querySelectorAll('${orderRows}')].at(-1)`));
  await page.key('a',4);
  await page.wait("document.querySelectorAll('tr[aria-selected=true]').length===20");
  const id=await page.js('document.activeElement.dataset.id');
  await page.key('Enter');
  await page.wait(`document.querySelector('main').dataset.location==='form/sale.order/${id}'`);
  assert.equal(s.actions('list.open').at(-1).context.id,id);
  await s.clean();
});

test('table: the headings stand on one line, with and without a button', async t => {
  const {page,clean}=await openMadang(t,{location:'list/sale.order'});
  await page.wait("document.querySelector('madang-table thead th')");
  const middles=await page.js(`[...document.querySelectorAll('madang-table thead th')].filter(c=>c.offsetParent&&!c.matches('.check')&&c.textContent.trim()).map(c=>{
    const words=document.createRange();
    words.selectNodeContents(document.createTreeWalker(c,NodeFilter.SHOW_TEXT,n=>n.data.trim()?1:3).nextNode());
    const {top,bottom}=words.getBoundingClientRect();
    return (top+bottom)/2;
  })`);
  assert.ok(middles.length>4 && Math.max(...middles)-Math.min(...middles)<=1,String(middles));
  await clean();
});

function filtersWithNineConditions(app) {
  const screen=app.screen.bind(app);
  const facets=Array.from({length:9},(_,i)=>({id:'f'+i,label:'조건 이름 '+i,group:String(i)}));
  app.screen=location=>{
    const reply=screen(location);
    if(location==='list/sale.order') reply.createSurface.dataModel.facets=facets;
    return reply;
  };
  const query=app.list_query.bind(app);
  app.list_query=context=>query(context).map(message=>{
    const update=message.updateDataModel;
    if(update?.path==='/facets') update.value=facets;
    return message;
  });
}
test('filter bar: the conditions stand beside the search or have a row of their own, all together',async t=>{
  const {page,clean}=await openMadang(t,{location:'list/sale.order',setup:filtersWithNineConditions});
  for(const width of [1000,1700]){
    await page.size(width,800);
    await page.wait("document.querySelectorAll('[data-facet]').length===9");
    assert.ok(await page.js(`(()=>{
      const b=e=>e.getBoundingClientRect(), top=b(document.querySelector('.filter-top'));
      const facets=[...document.querySelectorAll('[data-facet]')].map(b);
      const group=document.querySelector('.group-select span');
      const r=document.createRange();r.selectNodeContents(group);
      return facets.every(box=>box.left>=top.left && box.right<=top.right && box.top>=top.bottom) &&
        new Set(facets.map(box=>box.top)).size===1 && r.getClientRects().length===1;
    })()`),String(width));
  }
  await clean();
});
test('filter bar: on a telephone the conditions fade out where there are more',async t=>{
  const s=await openMadang(t,{location:'list/sale.order',setup:filtersWithNineConditions});
  const {page}=s;
  await page.size(390,780);
  await page.wait("document.querySelectorAll('[data-facet]').length===9");
  assert.ok(await page.js(`(()=>{
    const row=document.querySelector('.facets'), box=row.getBoundingClientRect();
    const facets=[...row.querySelectorAll('button')].map(e=>e.getBoundingClientRect());
    return row.scrollWidth===row.clientWidth && new Set(facets.map(rect=>rect.top)).size>1 &&
      facets.every(rect=>rect.width>0 && rect.left>=box.left && rect.right<=box.right);
  })()`));
  await page.click('[data-facet=f8]');
  await page.wait("document.querySelector('[data-facet=f8]')?.ariaPressed==='true'");
  assert.deepEqual(s.actions('list.query').at(-1).context.facets,['f8']);
  await s.clean();
});
