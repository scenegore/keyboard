import re,sys
FW,HDR,OUT=sys.argv[1:4]
d=open(FW,'rb').read(); h=open(HDR).read()
sfr={int(a,16):n for n,a in re.findall(r'^SFR\((\w+), (0x\w+)\)',h,re.M)}
xs={int(a,16):n for n,a in re.findall(r'^SFRX\((\w+), (0x\w+)\)',h,re.M)}
bits={int(a,16)+int(b):n for n,a,b in re.findall(r'^SBIT\((\w+), (0x\w+), (\d)\)',h,re.M)}
def D(a): return sfr.get(a,'SFR_%02X'%a) if a>=128 else '%02Xh'%a
def B(b):
    if b in bits: return bits[b]
    return '%s.%d'%((D(b&0xf8)) if b>=128 else '%02Xh'%(0x20+(b>>3)),b&7)
def s8(x): return x-256 if x>127 else x
alu={2:'ADD',3:'ADDC',4:'ORL',5:'ANL',6:'XRL',9:'SUBB'}
def R(n): return '@R%d'%(n&1) if n in(6,7) else 'R%d'%(n-8)
def dec(p):
    o=d[p]; a=d[(p+1)&0xffff]; b=d[(p+2)&0xffff]; hi,lo=o>>4,o&15
    rel2=(p+2+s8(a))&0xffff; rel3=(p+3+s8(b))&0xffff; n3=p+3
    if lo==1:
        t=((p+2)&0xf800)|((o>>5)<<8)|a
        return 2,('ACALL' if o&0x10 else 'AJMP')+' %04X'%t,('call' if o&0x10 else 'jmp'),t
    one={0:'NOP',3:'RR A',0x13:'RRC A',0x23:'RL A',0x33:'RLC A',4:'INC A',0x14:'DEC A',0xa3:'INC DPTR',0x73:'JMP @A+DPTR',0x83:'MOVC A,@A+PC',0x93:'MOVC A,@A+DPTR',0x84:'DIV AB',0xa4:'MUL AB',0xb3:'CPL C',0xc3:'CLR C',0xd3:'SETB C',0xc4:'SWAP A',0xd4:'DA A',0xe0:'MOVX A,@DPTR',0xf0:'MOVX @DPTR,A',0xe2:'MOVX A,@R0',0xe3:'MOVX A,@R1',0xf2:'MOVX @R0,A',0xf3:'MOVX @R1,A',0xe4:'CLR A',0xf4:'CPL A',0x22:'RET',0x32:'RETI',0xa5:'DB A5'}
    if o in one: return 1,one[o],('end' if o in(0x22,0x32,0x73,0xa5) else ''),None
    if o==2: return 3,'LJMP %04X'%(a<<8|b),'jmp',a<<8|b
    if o==0x12: return 3,'LCALL %04X'%(a<<8|b),'call',a<<8|b
    if o==0x80: return 2,'SJMP %04X'%rel2,'jmp',rel2
    if o in(0x40,0x50,0x60,0x70): return 2,{4:'JC',5:'JNC',6:'JZ',7:'JNZ'}[hi]+' %04X'%rel2,'br',rel2
    if o in(0x10,0x20,0x30): return 3,{1:'JBC',2:'JB',3:'JNB'}[hi]+' %s,%04X'%(B(a),rel3),'br',rel3
    if o==0x90:
        v=a<<8|b; return 3,'MOV DPTR,#%04X'%v+(' ; '+xs[v] if v in xs else ''),'',None
    for c,m in {5:'INC %s',0x15:'DEC %s',0xc0:'PUSH %s',0xd0:'POP %s',0xc5:'XCH A,%s',0xe5:'MOV A,%s',0xf5:'MOV %s,A',0x42:'ORL %s,A',0x52:'ANL %s,A',0x62:'XRL %s,A'}.items():
        if o==c: return 2,m%D(a),'',None
    for c,m in {0x43:'ORL',0x53:'ANL',0x63:'XRL',0x75:'MOV'}.items():
        if o==c: return 3,'%s %s,#%02X'%(m,D(a),b),'',None
    if o==0x85: return 3,'MOV %s,%s'%(D(b),D(a)),'',None
    for c,m in {0x72:'ORL C,%s',0x82:'ANL C,%s',0xa0:'ORL C,/%s',0xb0:'ANL C,/%s',0xa2:'MOV C,%s',0x92:'MOV %s,C',0xb2:'CPL %s',0xc2:'CLR %s',0xd2:'SETB %s'}.items():
        if o==c: return 2,m%B(a),'',None
    if o==0x74: return 2,'MOV A,#%02X'%a,'',None
    if o==0xb4: return 3,'CJNE A,#%02X,%04X'%(a,rel3),'br',rel3
    if o==0xb5: return 3,'CJNE A,%s,%04X'%(D(a),rel3),'br',rel3
    if o==0xd5: return 3,'DJNZ %s,%04X'%(D(a),rel3),'br',rel3
    if hi in alu and lo==4: return 2,'%s A,#%02X'%(alu[hi],a),'',None
    if hi in alu and lo==5: return 2,'%s A,%s'%(alu[hi],D(a)),'',None
    r=R(lo)
    if hi in alu: return 1,'%s A,%s'%(alu[hi],r),'',None
    if hi==0: return 1,'INC '+r,'',None
    if hi==1: return 1,'DEC '+r,'',None
    if hi==7: return 2,'MOV %s,#%02X'%(r,a),'',None
    if hi==8: return 2,'MOV %s,%s'%(D(a),r),'',None
    if hi==10: return 2,'MOV %s,%s'%(r,D(a)),'',None
    if hi==11: return 3,'CJNE %s,#%02X,%04X'%(r,a,rel3),'br',rel3
    if hi==12: return 1,'XCH A,'+r,'',None
    if hi==13: return (2,'DJNZ %s,%04X'%(r,rel2),'br',rel2) if lo>7 else (1,'XCHD A,'+r,'',None)
    if hi==14: return 1,'MOV A,'+r,'',None
    if hi==15: return 1,'MOV %s,A'%r,'',None
    return 1,'DB %02X'%o,'end',None
ins={};calls={};tables={}
work=[0]+[v for v in range(3,0x73,8) if d[v] in(2,)]
funcs=set(work)
# Keil helpers: a callee that pops its return address into DPTR reads an inline table
def popret(t): return d[t:t+4]==bytes([0xd0,0x83,0xd0,0x82])
def ccase(p): # 1-byte switch: {addr16,val}*, 0000, default
    out=[];q=p
    while q<0xefff:
        t=d[q]<<8|d[q+1]
        if t==0: out.append((None,d[q+2]<<8|d[q+3]));return out,q+4
        out.append((d[q+2],t));q+=3
        if len(out)>200:break
    return None,q
def icase(p):
    out=[];q=p
    while q<0xefff:
        t=d[q]<<8|d[q+1]
        if t==0: out.append((None,d[q+2]<<8|d[q+3]));return out,q+4
        out.append((d[q+2]<<8|d[q+3],t));q+=4
        if len(out)>200:break
    return None,q
helpers={};orphans=set()
def go():
    while work:
        p=work.pop()
        while p<0xf000 and p not in ins:
            n,t,k,x=dec(p); ins[p]=(n,t,k,x)
            if k=='call':
                calls.setdefault(x,set()).add(p); funcs.add(x); work.append(x)
                if popret(x):
                    # width: ICASE helper compares B as well
                    body=d[x:x+0x30]; f=icase if bytes([0xb5,0xf0]) in body else ccase
                    helpers.setdefault(x,[f.__name__,0]);helpers[x][1]+=1
                    r,e=f(p+n)
                    if r: 
                        tables[p+n]=(e,r); work.extend(t for _,t in r)
                    break
            elif k=='jmp':
                calls.setdefault(x,set()).add(p); work.append(x); break
            elif k=='br': work.append(x)
            elif k=='end':
                if t=='JMP @A+DPTR':
                    q=p+1
                    while d[q]==2 and (d[q+1]<<8|d[q+2])<0xf000 and q-p<400:
                        work.append(q); q+=3
                break
            p+=n
go()
main=len(ins)
def clean(p):
    n=0;q=p
    while n<400 and q<0xee24:
        if q in ins: return n>=2
        i=dec(q)
        if d[q] in (0xa5,) or 'SFR_' in i[1] : return False
        n+=1
        if i[2]=='end' or i[2]=='jmp': return i[2]=='jmp' and i[3]<0xee24 or i[1] in('RET','RETI')
        if i[2]=='call' and not i[3]<0xee24: return False
        q+=i[0]
    return False
for r in range(60):
    c=[p for p in range(0x40,0xee24) if p not in ins and p-1 in ins and ins[p-1][1] in('RET','RETI') and clean(p) and d[p] in(0x90,0xe4,0x20,0x30,0x7f,0x78,0xc2,0xd2,0x12,0x53,0x43,0x75,0xef,0x8f)]
    if not c: break
    for p in c: orphans.add(p); funcs.add(p); work.append(p)
    go()
print('reached',main,'orphan functions',len(orphans))
json={}
with open(OUT,'w') as f:
    p=0
    while p<0xf000:
        if p in tables:
            e,r=tables[p]; f.write('%04X  SWITCH '%p+', '.join('%s->%04X'%('def' if v is None else '%02X'%v,t) for v,t in r)+'\n'); p=e; continue
        if p in ins:
            if p in funcs: f.write('\n; ==== F_%04X  callers: %s\n'%(p,' '.join('%04X'%c for c in sorted(calls.get(p,[]))[:12])))
            f.write('%04X  %s\n'%(p,ins[p][1])); p+=ins[p][0]
        else:
            q=p
            while q<0xf000 and q not in ins and q not in tables: q+=1
            f.write('%04X  DATA %d bytes: %s\n'%(p,q-p,d[p:min(q,p+48)].hex(' ')))
            p=q
print('instructions',len(ins),'code bytes',sum(i[0] for i in ins.values()),'functions',len(funcs),'switches',len(tables),'helpers',{hex(k):v for k,v in helpers.items()})
