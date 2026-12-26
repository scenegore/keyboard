import json,sys
F=sys.argv[1]; exec(open('usb_fixes.py').read().split('SEC=')[0])
i=retry(1)[4:]; size=i[13]|i[14]<<8
now=b''.join(bytes(retry(2,o&255,o>>8)[4:28]) for o in range(0,size,24))[:size]; f=json.load(open(F)); a=f['image']
print('firmware',i[12],'light',list(i[8:12]),'was',f['light'],'differences',[(k,a[k],now[k]) for k in range(min(len(a),size)) if a[k]!=now[k]],'hangs',retry(0x74,0xff)[4])
