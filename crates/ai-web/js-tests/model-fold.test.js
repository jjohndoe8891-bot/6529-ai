import { browser } from './browser.js';
for (const open of [false,true]) {
  browser(open ? 'Only the chosen model stays expanded after reorder' : 'Closed model folds stay closed', `
    const model = name => ({name,inputs:['text'],outputs:['text'],engines:['e'],totalBytes:1,licenseClass:'open',conditions:0,filesCid:'c',manifestCid:'m',onDisk:true});
    routes['/registry'] = {data:[model('first'),model('second')],index:'i'};
    const p = await show('models');
    q('.keyitem details').open = ${open};
    routes['/registry'].data.reverse(); p.openSection('models'); await settle();
    return [...document.querySelectorAll('.keyitem')].map(row => [row.querySelector('.kname .mono').textContent,row.querySelector('details').open]);
  `,[['second',false],['first',open]]);
}
