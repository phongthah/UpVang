from pathlib import Path
from playwright.sync_api import sync_playwright
import re
def read(rel):
    for root in ['overlay/frontend','up/frontend']:
        p=Path(root)/rel
        if p.exists(): return p.read_text()
    raise Exception(rel)
with sync_playwright() as pl:
    b=pl.chromium.launch(headless=True,channel='chrome')
    p=b.new_page(viewport={'width':1366,'height':768})
    p.set_default_timeout(6000)
    err=[]
    p.on('pageerror',lambda e: err.append(str(e)))
    html=read('index.html')
    p.set_content(re.sub(r'<script .*?</script>|<link [^>]+>', '',html))
    for css in re.findall('href="(css/[^"]+)"',html):
        p.add_style_tag(content=read(css))
    for js in re.findall('src="(js/[^"]+)"',html):
        p.add_script_tag(content=read(js))
    p.evaluate("""() => {
      window.schedules={}; window.calls=[];
      API.req=async(path,method,body)=>{
        if(path==='/api/settings')return {settings:body};
        if(path!=='/api/accounts/start-schedules')throw Error(path);
        if(method==='POST'){
          calls.push(body);
          for(const id of body.ids) if(body.remove)delete schedules[id];else schedules[id]={time:body.time};
        }
        return {ok:true,local_time:'03:59',schedules};
      };
      window.EventSource=class {addEventListener(){}};
      API.getState=async()=>APP_STATE.snapshot;
      document.dispatchEvent(new Event('DOMContentLoaded'));
    }""")
    p.wait_for_selector('[onclick="START_SCHEDULE.open()"]')
    p.evaluate("""() => {
      APP_STATE.snapshot.accounts=['a','b'].map(id=>({account:{id,server:'sv5'},display_label:id,runtime:{}}));
      APP_STATE.selectedIds.add('b');
    }""")
    button=p.locator('[onclick="START_SCHEDULE.open()"]')
    button.click()
    assert p.locator('[data-schedule-id=b]').is_checked()
    assert not p.locator('[data-schedule-id=a]').is_checked()
    p.locator('#scheduledStartEnabled').check()
    p.locator('#scheduledStartTime').fill('04:00')
    p.locator('#scheduledStartSave').click()
    assert p.evaluate('schedules')=={'b':{'time':'04:00'}}
    button.click()
    assert p.locator('#scheduledStartEnabled').is_checked()
    p.locator('#scheduledStartRemove').click()
    assert p.evaluate('schedules')=={}
    print('PASS schedule select, save, reload and cancel',p.evaluate('calls'))
    p.locator('[data-tab="train"]').click()
    for id in ['tKsGearEnabled','tBuyBar','tDropItems','tBuyTdlt']: p.locator('#'+id).check()
    for id,value in {'tKsSkipHp':'50','tKsRemoveIds':'682','tDropIds':'0,225,0','tBarThr':'100000000'}.items():p.locator('#'+id).fill(value)
    p.locator('[onclick="TAB_TRAIN.save()"]').click()
    got=p.evaluate("APP_STATE.snapshot.settings")
    for k,v in dict(ks_gear_enabled=True,ks_remove_ids=[682],ks_skip_hp_pct=50,auto_buy_gold_bar=True,auto_buy_tdlt=True,gold_bar_threshold=100000000,auto_drop_items=True,drop_item_ids=[0,225]).items():
        assert got.get(k)==v,(k,got.get(k),err)
    print('PASS KS, TDLT, drop, threshold')
    assert not err,err
    b.close()
