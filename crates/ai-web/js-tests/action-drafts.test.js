import { browser } from './browser.js';
const notice = `document.body.insertAdjacentHTML('beforeend','<div id="notice"><span id="notice-icon"></span><span id="notice-text"></span><button id="notice-key"></button></div>');`;
for (const accept of [false,true]) {
  browser(accept ? 'Stopping a session keeps unrelated drafts and live output' : 'Cancelling Stop keeps drafts and output', notice+`
    window.confirm = () => ${accept};
    const session = id => ({id,state:'running',offer:'vm',policy:{allow:[]},routes:[],net:{guest_ip:'1'},proxy:'p',record:{kind:'work',backend:'gvisor',run_ms:1,image_digest:'d',checkpoints:[],limits:{cpu_millis:1000,memory_bytes:1,disk_bytes:1,pids:1}}});
    routes['/vm/sessions'] = {data:[session('a'),session('b')]};
    routes['/vm/suspended'] = {data:[]}; routes['/vm/images'] = {data:[{host:true,name:'host'}]};
    routes['POST /vm/sessions/a/stop'] = () => routes['/vm/sessions'].data.shift().record;
    let done; routes['POST /vm/sessions/b/exec'] = () => new Promise(resolve=>done=resolve);
    await show('sessions');
    type(q('#session-memory'),'4096'); const cmd=q('#session-cmd-b'); type(cmd,'pwd'); cmd.form.requestSubmit(); await settle();
    button('Stop').click(); await settle();
    const busy = q('#session-cmd-b').form.querySelector('button').disabled;
    done({code:0,stdout:'answer123',stderr:''}); await settle();
    return [!!q('#session-cmd-a'),q('#session-memory').value,busy,root.textContent.includes('answer123')];
  `,[!accept,'4096',true,true]);
  browser(accept ? 'Revoking a key keeps the new key draft' : 'Cancelling Revoke keeps the new key draft', notice+`
    window.confirm = () => ${accept};
    const {startKeys}=await import('./keys.js'), page=await import('./page.js');
    for (const v of page.VIEWS) document.body.insertAdjacentHTML('beforeend','<section id="view-'+v+'"></section>');
    routes['/keys']={data:[{id:'a',name:'test',models:null,origins:[],createdAt:1,expiresAt:4000000000,revokedAt:null}]};
    routes['DELETE /keys/a']=()=>routes['/keys'].data.pop();
    location.hash='#keys'; startKeys(); page.showView('keys'); await settle();
    type(q('#newkey-name'),'another'); q('#newkey-sessions').click(); button('Revoke').click(); await settle();
    return [!!button('Revoke'),q('#newkey-name').value,q('#newkey-sessions').checked];
  `,[!accept,'another',true]);
}
