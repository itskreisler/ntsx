import * as OTPAuth from 'otpauth'
import QRCode from 'qrcode'

;(async () => {
  const secret = OTPAuth.Secret.fromBase32('JBSWY3DPEHPK3PXP')
  const totp = new OTPAuth.TOTP({ issuer: 'ntsx', label: 'ntsx', secret })
  console.log('totp code:', totp.generate())
  console.log('qr generated:', (await QRCode.toDataURL(totp.toString())).slice(0, 30))
})()
