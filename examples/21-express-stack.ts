import express from 'express'
import cors from 'cors'
import multer from 'multer'
import { z } from 'zod'

const app = express()
const upload = multer({ storage: multer.memoryStorage() })
app.use(cors())
app.use(express.json())

const schema = z.object({
  name: z.string().min(1),
  email: z.string().email(),
})

app.post('/upload', upload.single('file'), (req, res) => {
  const data = schema.parse(req.body)
  res.json({ data, file: req.file?.originalname, repo: 'itskreisler/ntsx' })
})

console.log('express-stack module initialized')
