import sys
d=open(sys.argv[1],'rb').read()
n={0:'.',0x28:'Ent',0x29:'Esc',0x2a:'Bksp',0x2b:'Tab',0x2c:'Space',0x2d:'-',0x2e:'=',0x2f:'[',0x30:']',0x31:'\\',0x32:'#ISO',0x33:';',0x34:"'",0x35:'`',0x36:',',0x37:'.',0x38:'/',0x39:'Caps',0x46:'PrSc',0x47:'ScrL',0x48:'Paus',0x49:'Ins',0x4a:'Home',0x4b:'PgUp',0x4c:'Del',0x4d:'End',0x4e:'PgDn',0x4f:'Right',0x50:'Left',0x51:'Down',0x52:'Up',0x64:'ISO\\',0x65:'Menu'}
n.update({4+i:chr(65+i) for i in range(26)});n.update({0x1e+i:'1234567890'[i] for i in range(10)});n.update({0x3a+i:'F%d'%(i+1) for i in range(12)})
mods={1:'LCtl',2:'LSft',4:'LAlt',8:'LGui',16:'RCtl',32:'RSft',64:'RAlt',128:'RGui'}
def k(e):
    if e==b'\0\0\0\0': return '--'
    if e[0]==0 and e[1]==0 and e[2]==0: return n.get(e[3],'k%02x'%e[3])
    return e.hex()
for t in range(8):
    b=0xbc00+t*0x200
    if not any(d[b:b+0x200]): continue
    print('== table',t,hex(b),'tail',d[b+17*24:b+0x200].hex())
    for r in range(6): print('r%d '%r+' '.join('%8s'%k(d[b+c*24+r*4:b+c*24+r*4+4]) for c in range(17)))
