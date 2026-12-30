import { browser } from './browser.js';
for (const readyAt of [9,12]) {
  browser(`IPFS reaches running after ${readyAt} seconds of startup`, `
    let seconds = -1;
    routes['/ipfs'] = () => ({state:seconds<0?'off':seconds<${readyAt}?'starting':'running',announce:false,fromPage:true,storageGb:10,port:4001,models:[],other:[],storedBytes:0,freeBytes:1});
    routes['POST /ipfs/settings'] = {};
    routes['POST /offers/ipfs'] = () => { seconds = Math.min(10,${readyAt}); return routes['/ipfs'](); };
    await show('ipfs'); button('Turn IPFS on').click(); await settle();
    const starting = root.textContent.includes('Starting.');
    seconds += 3;
    if (timers.has(3000)) await tick(3000);
    return [starting,!!q('#ipfs-limit'),timers.has(3000),calls.filter(([k])=>k==='/ipfs').length];
  `,[readyAt>10,true,false,readyAt>10?3:2]);
}
