import { browser } from './browser.js';
for (const picked of [false,true]) {
  browser(picked ? 'Lock releases Network poll after choosing provider' : 'Lock releases Network poll without provider', `
    const {chainCards,chainBusy} = await import('./provider-chain.js');
    routes['/chain'] = {api:'x',ruleVersion:1,runs:{channels:true}};
    routes['/chain/wallet'] = {exists:true,unlocked:true,address:'0xa',setup:{steps:[]}};
    routes['/chain/providers'] = {runs:true,providers:[{number:1,account:'0xb',keys:[],contact:[]}]};
    routes['/chain/models'] = {runs:false}; routes['/chain/channels'] = null;
    routes['POST /chain/wallet/lock'] = () => { routes['/chain/wallet'].unlocked=false; return {}; };
    box.append(...await chainCards(null,ctx));
    const pick = q('#chain-open-to'); pick.selectedIndex=Number(${picked}); pick.dispatchEvent(new Event('change'));
    const held = chainBusy(); button('Lock').click(); await settle();
    box.replaceChildren(...await chainCards(null,ctx));
    return [held,!!button('Unlock'),!!q('#chain-open-to'),chainBusy()];
  `,[picked,true,false,false]);
}
