import { browser } from './browser.js';
for (const [label,allow,recorded,expected] of [
  ['explicit wildcard',['*'],true,['*']], ['no hosts',[],true,[]],
  ['no proxy',null,false,[]], ['network default with proxy',null,true,['*']],
]) {
  browser('Saving hosts preserves '+label, `
    const {egressSection} = await import('./provider-egress.js');
    routes['/egress/routes'] = {data:[]};
    const session = {id:'a',state:'running',policy:{allow:${JSON.stringify(allow)}},egressRecorded:${recorded},routes:[]};
    routes['/vm/sessions'] = {data:[session]};
    routes['POST /vm/sessions/a/internet'] = session;
    Object.assign(offers,{host:{},internetAccess:{listen:'l'}});
    await egressSection.load(box,ctx);
    const hosts = q('#access-allow-a'); hosts.form.requestSubmit(); await settle();
    return [hosts.value,calls.find(([k])=>k==='POST /vm/sessions/a/internet')[1].allow];
  `,[Array.isArray(expected) ? expected.join(', ') : '',expected]);
}
