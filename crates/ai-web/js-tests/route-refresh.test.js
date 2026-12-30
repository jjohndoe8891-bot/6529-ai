import { browser } from './browser.js';
const setup = `
 const {egressSection} = await import('./provider-egress.js');
 document.body.insertAdjacentHTML('beforeend','<div id="notice"><span id="notice-icon"></span><span id="notice-text"></span><button id="notice-key"></button></div>');
 const route = name => ({name,base:'https://x',inject:{type:'bearer'},addedMs:1});
 let list = [route('one'),route('two')];
 routes['/egress/routes'] = () => ({data:list});
 routes['/vm/sessions'] = {data:[{id:'a',state:'running',policy:{allow:[]},routes:['one']}]};
 routes['DELETE /egress/routes/one'] = () => list.shift();
 routes['POST /vm/sessions/a/internet'] = {policy:{allow:['example.com']},routes:['two']};
 Object.assign(offers,{host:{},internetAccess:{listen:'l'}});
 await egressSection.load(box,ctx);
 const hosts = q('#access-allow-a'); type(hosts,'example.com'); q('#access-route-a-two').click();
`;
for (const remove of [false,true]) {
  browser(remove ? 'Removing a route keeps host edits and drops the stale tick' : 'Cancelling removal keeps both ticks', setup+`
    window.confirm = () => ${remove}; button('Remove').click(); await settle();
    hosts.form.requestSubmit(); await settle();
    return [!!q('#access-route-a-one'),calls.find(([k])=>k==='POST /vm/sessions/a/internet')[1]];
  `,[!remove,{allow:['example.com'],routes:remove ? ['two'] : ['one','two']}]);
}
