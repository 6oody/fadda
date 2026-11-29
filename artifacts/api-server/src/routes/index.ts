import { Router, type IRouter } from "express";
import healthRouter from "./health";
import faddaRouter from "./fadda";

const router: IRouter = Router();

router.use(healthRouter);
router.use(faddaRouter);

export default router;
